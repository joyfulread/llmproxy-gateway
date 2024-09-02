use std::{error::Error, task::Poll};

use actson::{feeder::JsonFeeder, JsonEvent, JsonParser};
use struson::writer::async_stream_writer::AsyncJsonStreamWriter;
use tokio::io::AsyncWrite;

use crate::{bool_value, expect_event, float, ignore_fill_input, int, nullable, string};

use super::{
    fields::{stream_options::StreamOptionsState, value::NullableValueState},
    io::json_parse_error,
    ParseEvent, PushEvent, PushEventNotify,
};

/// [`openai::types::CreateChatCompletionRequest`]
pub enum ChatCompletionState {
    /// before anything
    S0ExpectingObject,
    /// inside the first `{` `}` pair
    S1InsideObjectLayer1,
    /// encountered a certain field
    S2InsideFieldLayer1(ChatCompletionField),
    Finished,
}

impl PushEventNotify for ChatCompletionState {
    async fn push_event<W: AsyncWrite + Unpin + Send, F: JsonFeeder>(
        &mut self,
        event: ParseEvent,
        parser: &JsonParser<F>,
        writer: &mut AsyncJsonStreamWriter<W>,
    ) -> Result<Poll<()>, std::io::Error> {
        match self {
            ChatCompletionState::S0ExpectingObject => {
                let event = ignore_fill_input!(event);
                expect_event!(event, JsonEvent::StartObject);
                *self = ChatCompletionState::S1InsideObjectLayer1;
                // write
                writer.begin_object().await?;
                Ok(Poll::Pending)
            }
            ChatCompletionState::S1InsideObjectLayer1 => {
                let event = ignore_fill_input!(event);
                match event {
                    JsonEvent::FieldName => {
                        let field_name_str = parser.current_str().map_err(json_parse_error)?;
                        let field_name = field_name_str.try_into()?;

                        // IMPORTANT: We give special treatment to StreamOptions
                        if !matches!(field_name, ChatCompletionField::StreamOptions(_)) {
                            writer.name(field_name_str).await?;
                        }
                        *self = ChatCompletionState::S2InsideFieldLayer1(field_name);
                        Ok(Poll::Pending)
                    }
                    JsonEvent::EndObject => {
                        *self = ChatCompletionState::Finished;
                        // TODO: before end_object() and `finish document`
                        // 1. check required fields.
                        // 2. compute total credit and data usage.
                        // 3. credit check.
                        // 4. add stream options.
                        // 5. end_object and finish_document
                        // TODO: Pending or Ready?
                        Ok(Poll::Pending)
                    }
                    _ => Err(json_parse_error(format!(
                        "error: expect `{:?}`, got `{:?}`",
                        "JsonEvent::FieldName | JsonEvent::EndObject", event
                    ))),
                }
            }
            ChatCompletionState::S2InsideFieldLayer1(inner) => {
                match inner.push_event(event, parser, writer).await {
                    Err(e) => Err(json_parse_error(format!(
                        "json parser error in field `{:?}`: `{:?}`",
                        inner,
                        e.source()
                    ))),
                    Ok(Poll::Pending) => Ok(Poll::Pending),
                    Ok(Poll::Ready(())) => {
                        *self = ChatCompletionState::S1InsideObjectLayer1;
                        Ok(Poll::Pending)
                    }
                }
            }
            ChatCompletionState::Finished => todo!(),
        }
    }
}

/// [`openai::types::CreateChatCompletionRequest`]
#[derive(Debug)]
pub enum ChatCompletionField {
    Messages,
    Model,
    FrequencyPenalty,
    LogitBias(NullableValueState),
    Logprobs,
    TopLogprobs,
    MaxTokens,
    N,
    PresencePenalty,
    ResponseFormat(NullableValueState),
    Seed,
    ServiceTier,
    Stop(NullableValueState),
    Stream,
    StreamOptions(StreamOptionsState),
    Temperature,
    TopP,
    Tools(NullableValueState),
    ToolChoice(NullableValueState),
    ParallelToolCalls,
    User,
    FunctionCall(NullableValueState),
}

impl PushEventNotify for ChatCompletionField {
    async fn push_event<W: AsyncWrite + Unpin + Send, F: JsonFeeder>(
        &mut self,
        event: ParseEvent,
        parser: &JsonParser<F>,
        writer: &mut AsyncJsonStreamWriter<W>,
    ) -> Result<Poll<()>, std::io::Error> {
        // Only Messages needs FillInput Event
        if let ChatCompletionField::Messages = self {
            // do something here and return
            return Ok(Poll::Ready(()));
        }

        // ignore fill_input event for all other fields
        let event = ignore_fill_input!(event);
        match self {
            ChatCompletionField::Messages => {
                // already processed
                unreachable!()
            }
            ChatCompletionField::Model => {
                // required
                string!(writer, parser, event);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::FrequencyPenalty => {
                nullable!(event, {
                    writer.null_value().await?;
                });
                float!(writer, parser, event, f32);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::LogitBias(inner) => {
                inner
                    .push_event(ParseEvent::Json(event), parser, writer)
                    .await
            }
            ChatCompletionField::Logprobs => {
                nullable!(event, {
                    writer.null_value().await?;
                });
                bool_value!(writer, parser, event);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::TopLogprobs => {
                nullable!(event, {
                    writer.null_value().await?;
                });
                int!(writer, parser, event, u8);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::MaxTokens => {
                nullable!(event, {
                    writer.null_value().await?;
                });
                int!(writer, parser, event, u32);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::N => {
                nullable!(event, {
                    writer.null_value().await?;
                });
                int!(writer, parser, event, u8);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::PresencePenalty => {
                nullable!(event, {
                    writer.null_value().await?;
                });
                float!(writer, parser, event, f32);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::ResponseFormat(inner) => {
                inner
                    .push_event(ParseEvent::Json(event), parser, writer)
                    .await
            }
            ChatCompletionField::Seed => {
                nullable!(event, {
                    writer.null_value().await?;
                });
                int!(writer, parser, event, i64);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::ServiceTier => {
                nullable!(event, {
                    writer.null_value().await?;
                });
                string!(writer, parser, event);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::Stop(inner) => {
                inner
                    .push_event(ParseEvent::Json(event), parser, writer)
                    .await
            }
            ChatCompletionField::Stream => {
                nullable!(event, {
                    writer.null_value().await?;
                });
                // TODO: add CX to record information
                bool_value!(writer, parser, event);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::StreamOptions(inner) => {
                nullable!(event, {
                    // IMPORTANT: do not write anything about StreamOptions, yet.
                });
                inner.push_event(event, parser, writer).await
            }
            ChatCompletionField::Temperature => {
                nullable!(event, {
                    writer.null_value().await?;
                });
                float!(writer, parser, event, f32);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::TopP => {
                nullable!(event, {
                    writer.null_value().await?;
                });
                float!(writer, parser, event, f32);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::Tools(inner) => {
                inner
                    .push_event(ParseEvent::Json(event), parser, writer)
                    .await
            }
            ChatCompletionField::ToolChoice(inner) => {
                inner
                    .push_event(ParseEvent::Json(event), parser, writer)
                    .await
            }
            ChatCompletionField::ParallelToolCalls => {
                nullable!(event, {
                    writer.null_value().await?;
                });
                bool_value!(writer, parser, event);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::User => {
                nullable!(event, {
                    writer.null_value().await?;
                });
                string!(writer, parser, event);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::FunctionCall(inner) => {
                inner
                    .push_event(ParseEvent::Json(event), parser, writer)
                    .await
            }
        }
    }
}

#[derive(Debug)]
pub enum ChatCompletionFieldInner {
    Messages,
}

impl TryFrom<&str> for ChatCompletionField {
    type Error = std::io::Error;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        let output = match value {
            "messages" => ChatCompletionField::Messages,
            "model" => ChatCompletionField::Model,
            "frequency_penalty" => ChatCompletionField::FrequencyPenalty,
            "logit_bias" => ChatCompletionField::LogitBias(NullableValueState::new()),
            "logprobs" => ChatCompletionField::Logprobs,
            "top_logprobs" => ChatCompletionField::TopLogprobs,
            "max_tokens" => ChatCompletionField::MaxTokens,
            "n" => ChatCompletionField::N,
            "presence_penalty" => ChatCompletionField::PresencePenalty,
            "response_format" => ChatCompletionField::ResponseFormat(NullableValueState::new()),
            "seed" => ChatCompletionField::Seed,
            "service_tier" => ChatCompletionField::ServiceTier,
            "stop" => ChatCompletionField::Stop(NullableValueState::new()),
            "stream" => ChatCompletionField::Stream,
            "stream_options" => ChatCompletionField::StreamOptions(StreamOptionsState::Init),
            "temperature" => ChatCompletionField::Temperature,
            "top_p" => ChatCompletionField::TopP,
            "tools" => ChatCompletionField::Tools(NullableValueState::new()),
            "tool_choice" => ChatCompletionField::ToolChoice(NullableValueState::new()),
            "parallel_tool_calls" => ChatCompletionField::ParallelToolCalls,
            "user" => ChatCompletionField::User,
            "function_call" => ChatCompletionField::FunctionCall(NullableValueState::new()),
            unknown_field => {
                return Err(json_parse_error(format!("unknown field: {unknown_field}")))
            }
        };
        Ok(output)
    }
}
