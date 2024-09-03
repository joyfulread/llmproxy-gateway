use crate::{
    expect_event, ignore_fill_input,
    parser::{
        chat_completion::ChatCompletionContext, io::json_parse_error, ParseEvent, PushEventNotify,
    },
    tokenizer::token_count_info,
};
use actson::JsonEvent;
use json_stream_writer::AsyncJsonStreamWriter;
use std::task::Poll;
use tokio::io::AsyncWrite;

use super::{proto::ChatCompletionRequestMessage, value::NullableValueState};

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
        to_remote: NullableValueState,
        to_local: NullableValueState,
        local: Option<Box<AsyncJsonStreamWriter<Vec<u8>>>>,
    },
    Finished,
}

impl PushEventNotify for MessagesState {
    type Ctx = ChatCompletionContext;

    async fn push_event<W: AsyncWrite + Send + Unpin, F: actson::feeder::JsonFeeder>(
        &mut self,
        event: ParseEvent,
        parser: &actson::JsonParser<F>,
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
                        let mut to_local = NullableValueState::new();
                        let mut to_remote = NullableValueState::new();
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
                    let mut buffer = local.take().unwrap().into_inner();
                    let message: ChatCompletionRequestMessage<'_> =
                        serde_json::from_slice(&buffer).map_err(json_parse_error)?;
                    token_count_info(&mut ctx.token_count_info, message)?;

                    // clear buffer for message parsing reuse.
                    self.count += 1;
                    buffer.clear();
                    self.state = MessagesStateInner::InArray(Some(buffer));
                }
                Ok(Poll::Pending)
            }
            MessagesStateInner::Finished => Ok(Poll::Ready(())),
        }
    }
}
