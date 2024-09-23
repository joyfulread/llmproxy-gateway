use std::task::Poll;

use actson::{
    feeder::JsonFeeder, options::JsonParserOptionsBuilder, tokio::AsyncBufReaderJsonFeeder,
    JsonEvent, JsonParser,
};
use chat_completion::{ChatCompletionContext, ChatCompletionState};
use io::json_parse_error;
use json_stream_writer::AsyncJsonStreamWriter;
use tokio::{
    io::{AsyncRead, AsyncWrite, BufReader},
    time::timeout,
};

use crate::{
    tokenizer::TokenCountInfo, upstream::ModelBlackWhiteList, FILL_BUF_TIMEOUT, JSON_BUFFER_LIMIT,
    JSON_MAX_DEPTH,
};

pub mod chat_completion;
pub mod fields;
pub mod io;
pub mod macros;

#[derive(Clone, Copy, Debug)]
pub enum ParseEvent {
    /// Sent after parser has been pushed new buffer.
    FillInput,
    Json(JsonEvent),
}

pub trait PushEventNotify {
    type Ctx;

    /// If ready is returned, return to json upper layer.
    async fn push_event<W: AsyncWrite + Unpin + Send, F: JsonFeeder>(
        &mut self,
        event: ParseEvent,
        parser: &mut JsonParser<F>,
        writer: &mut AsyncJsonStreamWriter<W>,
        cx: &mut Self::Ctx,
    ) -> Result<Poll<()>, std::io::Error>;
}

#[derive(Clone, Debug)]
pub struct DataUsage(pub usize);

pub struct RequestInfo {
    pub model: String,
    pub is_stream: bool,
    pub token_count_info: Vec<TokenCountInfo>,
}

/// This is the entry API for the parser module.
pub async fn parse_chat_completion<R, W>(
    reader: R,
    writer: W,
    model_black_white_list: Option<ModelBlackWhiteList>,
) -> (
    Result<(RequestInfo, ShouldSend<W>), std::io::Error>,
    DataUsage,
)
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin + Send,
{
    let mut json_parser = JsonParser::new_with_options(
        AsyncBufReaderJsonFeeder::new(BufReader::new(reader)),
        JsonParserOptionsBuilder::default()
            .with_max_depth(JSON_MAX_DEPTH)
            .with_max_buffer(Some(JSON_BUFFER_LIMIT))
            .with_streaming(false)
            .build(),
    );
    let mut parser_state = ChatCompletionState::Init;
    let mut parser_context = ChatCompletionContext {
        model_black_white_list,
        ..Default::default()
    };
    let mut output_writer = AsyncJsonStreamWriter::new(writer);

    let output = parse_loop(
        &mut parser_context,
        &mut json_parser,
        &mut parser_state,
        &mut output_writer,
    )
    .await;

    let data_usage = DataUsage(json_parser.parsed_bytes());

    if let Err(e) = output {
        return (Err(e), data_usage);
    }

    let Some(model) = parser_context.model else {
        return (Err(json_parse_error("`model` not provided")), data_usage);
    };

    let request_info = RequestInfo {
        model,
        is_stream: parser_context.stream.is_some_and(|s| s),
        token_count_info: parser_context.token_count_info,
    };

    (Ok((request_info, ShouldSend { output_writer })), data_usage)
}

pub struct ShouldSend<W> {
    output_writer: AsyncJsonStreamWriter<W>,
}

impl<W> ShouldSend<W>
where
    W: AsyncWrite + Unpin + Send,
{
    pub async fn confirm(mut self, is_stream: bool) -> std::io::Result<()> {
        if is_stream {
            // write stream options to obtain usage.
            self.output_writer.name("stream_options").await?;
            self.output_writer.begin_object().await?;
            self.output_writer.name("include_usage").await?;
            self.output_writer.bool_value(true).await?;
            self.output_writer.end_object().await?;
        }
        self.output_writer.end_object().await?;
        self.output_writer.finish_document().await?;
        Ok(())
    }
}

async fn parse_loop<R, W>(
    parser_context: &mut ChatCompletionContext,
    json_parser: &mut JsonParser<AsyncBufReaderJsonFeeder<R>>,
    parser_state: &mut ChatCompletionState,
    output_writer: &mut AsyncJsonStreamWriter<W>,
) -> Result<(), std::io::Error>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin + Send,
{
    while let Some(event) = json_parser.next_event().map_err(json_parse_error)? {
        let _ = match event {
            JsonEvent::NeedMoreInput => {
                let fill_result_timeout = timeout(FILL_BUF_TIMEOUT, json_parser.feeder.fill_buf());
                match fill_result_timeout.await {
                    Ok(Ok(_)) => Ok(()),
                    Ok(Err(e)) => Err(json_parse_error(e)),
                    Err(_) => Err(json_parse_error("read timeout")),
                }?;
                parser_state
                    .push_event(
                        ParseEvent::FillInput,
                        json_parser,
                        output_writer,
                        parser_context,
                    )
                    .await?
            }
            event => {
                parser_state
                    .push_event(
                        ParseEvent::Json(event),
                        json_parser,
                        output_writer,
                        parser_context,
                    )
                    .await?
            }
        };
    }
    Ok(())
}

#[cfg(test)]
#[allow(deprecated)]
mod test_chat_completion {
    use async_openai::types::*;
    use std::collections::{HashMap, HashSet};

    use crate::{parser::parse_chat_completion, upstream::ModelBlackWhiteList};

    async fn test_with_data(data: &CreateChatCompletionRequest) -> CreateChatCompletionRequest {
        test_with_bw_list(data, None).await
    }

    async fn test_with_bw_list(
        data: &CreateChatCompletionRequest,
        bw_list: Option<ModelBlackWhiteList>,
    ) -> CreateChatCompletionRequest {
        let json = serde_json::to_vec(&data).unwrap();
        let mut output = Vec::new();
        let (parse_result, _) = parse_chat_completion(json.as_slice(), &mut output, bw_list).await;
        let (context, should_send) = parse_result.unwrap();
        should_send.confirm(context.is_stream).await.unwrap();
        let messages: Result<CreateChatCompletionRequest, _> = serde_json::from_slice(&output);
        messages.unwrap()
    }

    #[tokio::test]
    async fn test_simple_request() {
        let test_struct = CreateChatCompletionRequest {
            messages: vec![ChatCompletionRequestMessage::User(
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
            )],
            model: "gpt-4o".into(),
            ..Default::default()
        };
        let output = test_with_data(&test_struct).await;
        assert_eq!(test_struct, output);
    }

    #[tokio::test]
    async fn test_request_with_max_tokens_and_temperature() {
        let test_struct = CreateChatCompletionRequest {
            messages: vec![ChatCompletionRequestMessage::User(
                ChatCompletionRequestUserMessage {
                    content: ChatCompletionRequestUserMessageContent::Text(
                        "Describe the weather.".into(),
                    ),
                    name: None,
                },
            )],
            model: "gpt-3.5-turbo".into(),
            max_tokens: Some(150),
            temperature: Some(0.7),
            ..Default::default()
        };
        let output = test_with_data(&test_struct).await;
        assert_eq!(test_struct, output);
    }

    #[tokio::test]
    async fn test_request_with_bw_list() {
        let test_struct = CreateChatCompletionRequest {
            messages: vec![ChatCompletionRequestMessage::User(
                ChatCompletionRequestUserMessage {
                    content: ChatCompletionRequestUserMessageContent::Text(
                        "Describe the weather.".into(),
                    ),
                    name: None,
                },
            )],
            model: "gpt-4o".into(),
            max_tokens: Some(150),
            temperature: Some(0.7),
            ..Default::default()
        };
        let json = serde_json::to_vec(&test_struct).unwrap();
        let mut output = Vec::new();
        let (parse_result, _) = parse_chat_completion(
            json.as_slice(),
            &mut output,
            Some(ModelBlackWhiteList::BlackList(HashSet::from_iter([
                "gpt-4o".to_string(),
            ]))),
        )
        .await;
        let Err(e) = parse_result else {
            panic!("expected err");
        };
        assert!(e
            .into_inner()
            .unwrap()
            .to_string()
            .contains("model in black list"));
    }

    #[tokio::test]
    async fn test_request_with_max_tokens_and_temperature_int() {
        let json = r#"{"messages":[{"role":"user","content":"Describe the weather."}],"model":"gpt-3.5-turbo","max_tokens":150,"service_tier":null,"temperature":1}"#;
        let mut output = Vec::new();
        let (parse_result, _) = parse_chat_completion(json.as_bytes(), &mut output, None).await;
        let (context, should_send) = parse_result.unwrap();
        should_send.confirm(context.is_stream).await.unwrap();
        let output: CreateChatCompletionRequest = serde_json::from_slice(&output).unwrap();
        let expected: CreateChatCompletionRequest =
            serde_json::from_slice(json.as_bytes()).unwrap();
        assert_eq!(expected, output);
    }

    #[tokio::test]
    async fn test_request_with_multiple_messages_and_tools() {
        let test_struct = CreateChatCompletionRequest {
            messages: vec![
                ChatCompletionRequestMessage::User(ChatCompletionRequestUserMessage {
                    content: ChatCompletionRequestUserMessageContent::Array(vec![
                        ChatCompletionRequestUserMessageContentPart::Text(
                            ChatCompletionRequestMessageContentPartText {
                                text: "Hello".into(),
                            },
                        ),
                    ]),
                    name: Some("user1".into()),
                }),
                ChatCompletionRequestMessage::System(ChatCompletionRequestSystemMessage {
                    content: ChatCompletionRequestSystemMessageContent::Text(
                        "System message".into(),
                    ),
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
            ],
            model: "gpt-4".into(),
            tools: Some(vec![ChatCompletionTool {
                r#type: ChatCompletionToolType::Function,
                function: FunctionObject {
                    name: "example_function".into(),
                    description: Some("This is an example function.".into()),
                    parameters: None,
                    strict: Some(true),
                },
            }]),
            ..Default::default()
        };
        let output = test_with_data(&test_struct).await;
        assert_eq!(test_struct, output);
    }

    #[tokio::test]
    async fn test_request_with_stop_sequences() {
        let test_struct = CreateChatCompletionRequest {
            messages: vec![ChatCompletionRequestMessage::User(
                ChatCompletionRequestUserMessage {
                    content: ChatCompletionRequestUserMessageContent::Text(
                        "What's the time?".into(),
                    ),
                    name: None,
                },
            )],
            model: "gpt-3.5-turbo".into(),
            stop: Some(Stop::StringArray(vec!["time".into()])),
            ..Default::default()
        };
        let output = test_with_data(&test_struct).await;
        assert_eq!(test_struct, output);
    }

    #[tokio::test]
    async fn test_request_with_frequency_penalty_and_presence_penalty() {
        let test_struct = CreateChatCompletionRequest {
            messages: vec![ChatCompletionRequestMessage::User(
                ChatCompletionRequestUserMessage {
                    content: ChatCompletionRequestUserMessageContent::Text(
                        "Tell me a joke.".into(),
                    ),
                    name: None,
                },
            )],
            model: "gpt-3.5-turbo".into(),
            frequency_penalty: Some(0.5),
            presence_penalty: Some(0.3),
            ..Default::default()
        };
        let output = test_with_data(&test_struct).await;
        assert_eq!(test_struct, output);
    }

    #[tokio::test]
    async fn test_request_with_top_p_sampling() {
        let test_struct = CreateChatCompletionRequest {
            messages: vec![ChatCompletionRequestMessage::User(
                ChatCompletionRequestUserMessage {
                    content: ChatCompletionRequestUserMessageContent::Text(
                        "What's the capital of France?".into(),
                    ),
                    name: None,
                },
            )],
            model: "gpt-4".into(),
            top_p: Some(0.9),
            ..Default::default()
        };
        let output = test_with_data(&test_struct).await;
        assert_eq!(test_struct, output);
    }

    #[tokio::test]
    async fn test_request_with_logit_bias() {
        let mut logit_bias = HashMap::new();
        logit_bias.insert("50256".into(), serde_json::json!(-100));

        let test_struct = CreateChatCompletionRequest {
            messages: vec![ChatCompletionRequestMessage::User(
                ChatCompletionRequestUserMessage {
                    content: ChatCompletionRequestUserMessageContent::Text(
                        "How to be happy?".into(),
                    ),
                    name: None,
                },
            )],
            model: "gpt-4".into(),
            logit_bias: Some(logit_bias),
            ..Default::default()
        };
        let output = test_with_data(&test_struct).await;
        assert_eq!(test_struct, output);
    }

    #[tokio::test]
    async fn test_request_with_stream() {
        let mut test_struct = CreateChatCompletionRequest {
            messages: vec![ChatCompletionRequestMessage::User(
                ChatCompletionRequestUserMessage {
                    content: ChatCompletionRequestUserMessageContent::Text(
                        "Stream this response.".into(),
                    ),
                    name: None,
                },
            )],
            model: "gpt-3.5-turbo".into(),
            stream: Some(true),
            stream_options: None,
            ..Default::default()
        };
        let output = test_with_data(&test_struct).await;
        test_struct.stream_options = Some(ChatCompletionStreamOptions {
            include_usage: true,
        });
        assert_eq!(test_struct, output);
    }

    #[tokio::test]
    async fn test_request_with_no_stream() {
        let mut test_struct = CreateChatCompletionRequest {
            messages: vec![ChatCompletionRequestMessage::User(
                ChatCompletionRequestUserMessage {
                    content: ChatCompletionRequestUserMessageContent::Text(
                        "Stream this response.".into(),
                    ),
                    name: None,
                },
            )],
            model: "gpt-3.5-turbo".into(),
            stream: None,
            stream_options: Some(ChatCompletionStreamOptions {
                include_usage: true,
            }),
            ..Default::default()
        };
        let output = test_with_data(&test_struct).await;
        test_struct.stream_options = None;
        assert_eq!(test_struct, output);
    }

    #[tokio::test]
    async fn test_request_with_seed() {
        let test_struct = CreateChatCompletionRequest {
            messages: vec![ChatCompletionRequestMessage::User(
                ChatCompletionRequestUserMessage {
                    content: ChatCompletionRequestUserMessageContent::Text(
                        "Generate deterministic response.".into(),
                    ),
                    name: None,
                },
            )],
            model: "gpt-3.5-turbo".into(),
            seed: Some(42),
            ..Default::default()
        };
        let output = test_with_data(&test_struct).await;
        assert_eq!(test_struct, output);
    }

    #[tokio::test]
    async fn test_request_with_service_tier() {
        let test_struct = CreateChatCompletionRequest {
            messages: vec![ChatCompletionRequestMessage::User(
                ChatCompletionRequestUserMessage {
                    content: ChatCompletionRequestUserMessageContent::Text(
                        "Service tier test.".into(),
                    ),
                    name: None,
                },
            )],
            model: "gpt-3.5-turbo".into(),
            service_tier: Some(ServiceTier::Default),
            ..Default::default()
        };
        let output = test_with_data(&test_struct).await;
        assert_eq!(test_struct, output);
    }

    #[tokio::test]
    async fn test_request_with_parallel_tool_calls() {
        let test_struct = CreateChatCompletionRequest {
            messages: vec![ChatCompletionRequestMessage::User(
                ChatCompletionRequestUserMessage {
                    content: ChatCompletionRequestUserMessageContent::Text(
                        "Test parallel tool calls.".into(),
                    ),
                    name: None,
                },
            )],
            model: "gpt-4".into(),
            parallel_tool_calls: Some(true),
            ..Default::default()
        };
        let output = test_with_data(&test_struct).await;
        assert_eq!(test_struct, output);
    }
}
