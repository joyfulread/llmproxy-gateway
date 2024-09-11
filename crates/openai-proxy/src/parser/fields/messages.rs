use crate::{
    expect_event, ignore_fill_input,
    parser::{
        chat_completion::ChatCompletionContext, fields::proto::ChatCompletionRequestMessage,
        io::json_parse_error, ParseEvent, PushEventNotify,
    },
    tokenizer::token_count_info,
};
use actson::JsonEvent;
use json_stream_writer::AsyncJsonStreamWriter;
use std::task::Poll;
use tokio::io::AsyncWrite;

use super::value::NullableValueState;

/// [`openai::types::CreateChatCompletionRequest::messages`]
#[derive(Debug)]
pub struct MessagesState {
    count: usize, // min: 1
    state: MessagesStateInner,
}

impl MessagesState {
    pub fn new() -> Self {
        Self {
            count: 0,
            state: MessagesStateInner::Init,
        }
    }
}

const INIT_BUFFER_SIZE: usize = 8 * 1024;

#[derive(Debug)]
pub enum MessagesStateInner {
    Init,
    InArray(Option<Vec<u8>>), // parser buffer reuse
    InMessage {
        to_remote: Box<NullableValueState>,
        to_local: Box<NullableValueState>,
        local: Option<Box<AsyncJsonStreamWriter<Vec<u8>>>>,
    },
    Finished,
}

impl PushEventNotify for MessagesState {
    type Ctx = ChatCompletionContext;

    async fn push_event<W: AsyncWrite + Send + Unpin, F: actson::feeder::JsonFeeder>(
        &mut self,
        event: ParseEvent,
        parser: &mut actson::JsonParser<F>,
        writer: &mut AsyncJsonStreamWriter<W>,
        ctx: &mut Self::Ctx,
    ) -> Result<Poll<()>, std::io::Error> {
        match &mut self.state {
            MessagesStateInner::Init => {
                let event = ignore_fill_input!(event);
                expect_event!(event, JsonEvent::StartArray);
                writer.begin_array().await?;
                self.state =
                    MessagesStateInner::InArray(Some(Vec::with_capacity(INIT_BUFFER_SIZE)));
                Ok(Poll::Pending)
            }
            MessagesStateInner::InArray(buffer) => {
                let event = ignore_fill_input!(event);
                match event {
                    JsonEvent::EndArray => {
                        if self.count == 0 {
                            Err(json_parse_error("must contain at least one message"))
                        } else {
                            writer.end_array().await?;
                            ctx.messages_count = self.count;
                            self.state = MessagesStateInner::Finished;
                            Ok(Poll::Ready(()))
                        }
                    }
                    JsonEvent::StartObject => {
                        // A local buffer to store object in the array.
                        // Safe unwrap: InArray is always constructed with `Some`.
                        let mut local = AsyncJsonStreamWriter::new(buffer.take().unwrap());

                        // Create two identical Nullable Value State
                        // NOTE: must write `to_remote` first, and `to_local` later
                        // since to_local clears the buffer out.
                        let mut to_remote = Box::new(NullableValueState::new_not_clean());
                        let mut to_local = Box::new(NullableValueState::new());
                        let start = ParseEvent::Json(JsonEvent::StartObject);

                        let _ = to_local
                            .push_event(start, parser, &mut local, &mut ())
                            .await?;
                        let _ = to_remote.push_event(start, parser, writer, &mut ()).await?;

                        self.state = MessagesStateInner::InMessage {
                            to_remote,
                            to_local,
                            local: Some(Box::new(local)),
                        };
                        Ok(Poll::Pending)
                    }
                    _ => Err(json_parse_error("expecting object in messages")),
                }
            }
            MessagesStateInner::InMessage {
                to_remote,
                to_local,
                local,
            } => {
                // Safe unwraps: `local` is always constructed with `Some`.
                let push_remote = to_remote.push_event(event, parser, writer, &mut ()).await?;
                let push_local = to_local
                    .push_event(event, parser, local.as_mut().unwrap(), &mut ())
                    .await?;
                debug_assert_eq!(push_local, push_remote);
                if let (Poll::Ready(()), Poll::Ready(())) = (push_remote, push_local) {
                    let local_writer = local.take().unwrap();
                    let mut message_buffer = local_writer.finish_document().await?;
                    let message: ChatCompletionRequestMessage =
                        serde_json::from_slice(&message_buffer).map_err(json_parse_error)?;
                    token_count_info(&mut ctx.token_count_info, message, &mut ctx.text_bytes)?;

                    // clear buffer for message parsing reuse.
                    self.count += 1;
                    message_buffer.clear();
                    self.state = MessagesStateInner::InArray(Some(message_buffer));
                }
                Ok(Poll::Pending)
            }
            MessagesStateInner::Finished => Ok(Poll::Ready(())),
        }
    }
}

#[cfg(test)]
#[allow(deprecated)]
mod test_messages {
    use async_openai::types::*;

    use crate::parser::fields::{messages::MessagesState, test_utils::test_json_parse};

    #[tokio::test]
    async fn test_zero_message_error() {
        let messages: Result<Vec<ChatCompletionRequestMessage>, _> =
            test_json_parse(b"[]", MessagesState::new()).await;
        messages
            .unwrap_err()
            .to_string()
            .contains("must contain at least one message");
    }

    #[tokio::test]
    async fn test_real_message() {
        let data = tokio::fs::read("tests/test_chat.json").await.unwrap();
        let messages: Result<crate::parser::fields::proto::ChatCompletionRequestMessage<'_>, _> =
            serde_json::from_slice(&data);
        messages.unwrap();
    }

    async fn test_with_data(data: Vec<ChatCompletionRequestMessage>) {
        let json = serde_json::to_vec(&data).unwrap();
        let messages: Result<Vec<ChatCompletionRequestMessage>, _> =
            test_json_parse(&json, MessagesState::new()).await;
        assert_eq!(messages.unwrap(), data);
    }

    #[tokio::test]
    async fn test_simple_one_text_message() {
        let test_struct = vec![ChatCompletionRequestMessage::User(
            ChatCompletionRequestUserMessage {
                content: ChatCompletionRequestUserMessageContent::Text("hello".to_string()),
                name: None,
            },
        )];
        test_with_data(test_struct).await
    }

    #[tokio::test]
    async fn test_simple_one_message() {
        let test_struct = vec![ChatCompletionRequestMessage::User(
            ChatCompletionRequestUserMessage {
                content: ChatCompletionRequestUserMessageContent::Array(vec![
                    ChatCompletionRequestUserMessageContentPart::Text(
                        ChatCompletionRequestMessageContentPartText {
                            text: "hellohellohellohellohellohellohellohellohello".into(),
                        },
                    ),
                    ChatCompletionRequestUserMessageContentPart::ImageUrl(
                        ChatCompletionRequestMessageContentPartImage {
                            image_url: ImageUrl {
                                url: "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAB4AAAAeCAIAA\
AC0Ujn1AAAAAXNSR0IArs4c6QAAAARnQU1BAACxjwv8YQUAAAAJcEhZcwAA\
DsMAAA7DAcdvqGQAAAEDSURBVEhLtZJBEoMwDAP7lr6nn+0LqUGChsVOwoG\
dvTSSNRz6Wh7jxvT7+wn9Y4LZae0e+rXLeBqjh45rBtOYgy4V9KYxlOpqRj\
mNiY4+uJBP41gOI5BM40w620AknTVwGgfSWQMK0tnOaRpV6ewCatLZxn8aJ\
emsAGXp7JhGLBX1wYlUtE4jkIpnwKGM9xeepG7mwblMpl2/CUbCJ7+6CnQz\
Aw5lvD/8DxGIpbMClKWzdjpASTq7gJp0tnGaDlCVzhpQkM52OB3gQDrbQCS\
dNSTTAc7kMAL5dIDjjj64UE4HmEh1NaM3HWAIulQwmA4wd+i4ZjwdYDR00G\
qWsyPrizLD76QCPOHqP2cAAAAAElFTkSuQmCC"
                                    .into(),
                                detail: Some(ImageDetail::High),
                            },
                        },
                    ),
                ]),
                name: None,
            },
        )];
        test_with_data(test_struct).await
    }

    #[tokio::test]
    async fn test_system_message() {
        let test_struct = vec![ChatCompletionRequestMessage::System(
            ChatCompletionRequestSystemMessage {
                content: ChatCompletionRequestSystemMessageContent::Text(
                    "System message content".into(),
                ),
                name: Some("system".into()),
            },
        )];
        test_with_data(test_struct).await
    }

    #[tokio::test]
    async fn test_assistant_message_with_text() {
        let test_struct = vec![ChatCompletionRequestMessage::Assistant(
            ChatCompletionRequestAssistantMessage {
                content: Some(ChatCompletionRequestAssistantMessageContent::Array(vec![
                    ChatCompletionRequestAssistantMessageContentPart::Text(
                        ChatCompletionRequestMessageContentPartText {
                            text: "Assistant message content".into(),
                        },
                    ),
                ])),
                refusal: None,
                name: Some("assistant".into()),
                tool_calls: None,
                function_call: None,
            },
        )];
        test_with_data(test_struct).await
    }

    #[tokio::test]
    async fn test_tool_message() {
        let test_struct = vec![ChatCompletionRequestMessage::Tool(
            ChatCompletionRequestToolMessage {
                content: ChatCompletionRequestToolMessageContent::Array(vec![
                    ChatCompletionRequestToolMessageContentPart::Text(
                        ChatCompletionRequestMessageContentPartText {
                            text: "Tool message content".into(),
                        },
                    ),
                ]),
                tool_call_id: "tool_123".into(),
            },
        )];
        test_with_data(test_struct).await
    }

    #[tokio::test]
    async fn test_function_message() {
        let test_struct = vec![ChatCompletionRequestMessage::Function(
            ChatCompletionRequestFunctionMessage {
                content: Some("Function return value".into()),
                name: "example_function".into(),
            },
        )];
        test_with_data(test_struct).await
    }

    #[tokio::test]
    async fn test_multiple_messages() {
        let test_struct = vec![
            ChatCompletionRequestMessage::User(ChatCompletionRequestUserMessage {
                content: ChatCompletionRequestUserMessageContent::Array(vec![
                    ChatCompletionRequestUserMessageContentPart::Text(
                        ChatCompletionRequestMessageContentPartText {
                            text: "User message".into(),
                        },
                    ),
                ]),
                name: Some("user1".into()),
            }),
            ChatCompletionRequestMessage::System(ChatCompletionRequestSystemMessage {
                content: ChatCompletionRequestSystemMessageContent::Text("System message".into()),
                name: None,
            }),
            ChatCompletionRequestMessage::Assistant(ChatCompletionRequestAssistantMessage {
                content: Some(ChatCompletionRequestAssistantMessageContent::Array(vec![
                    ChatCompletionRequestAssistantMessageContentPart::Text(
                        ChatCompletionRequestMessageContentPartText {
                            text: "Assistant reply".into(),
                        },
                    ),
                ])),
                refusal: None,
                name: None,
                tool_calls: None,
                function_call: None,
            }),
            ChatCompletionRequestMessage::Tool(ChatCompletionRequestToolMessage {
                content: ChatCompletionRequestToolMessageContent::Text("Tool message".into()),
                tool_call_id: "tool_124".into(),
            }),
        ];
        test_with_data(test_struct).await
    }
}
