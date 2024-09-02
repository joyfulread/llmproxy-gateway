use std::{error::Error, io::Write, task::Poll};

use actson::{feeder::JsonFeeder, JsonEvent, JsonParser};
use struson::writer::{JsonStreamWriter, JsonWriter};

use crate::{bool_value, expect_event, float, int, nullable, string};

use super::{
    fields::{
        function_call::FunctionCallState, logit_bias::LogitBiasState, stop::StopState,
        stream_options::StreamOptionsState, tool_choice::ToolChoiceState, value::ValueState,
    },
    io::json_parse_error,
    PushEvent,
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

impl PushEvent for ChatCompletionState {
    fn push_event<W: Write, F: JsonFeeder>(
        &mut self,
        event: JsonEvent,
        parser: &JsonParser<F>,
        writer: &mut JsonStreamWriter<W>,
    ) -> Result<Poll<()>, std::io::Error> {
        match self {
            ChatCompletionState::S0ExpectingObject => {
                expect_event!(event, JsonEvent::StartObject);
                *self = ChatCompletionState::S1InsideObjectLayer1;
                // write
                writer.begin_object()?;
                Ok(Poll::Pending)
            }
            ChatCompletionState::S1InsideObjectLayer1 => match event {
                JsonEvent::FieldName => {
                    let field_name_str = parser.current_str().map_err(json_parse_error)?;
                    let field_name = field_name_str.try_into()?;

                    // IMPORTANT: We give special treatment to StreamOptions
                    if !matches!(field_name, ChatCompletionField::StreamOptions(_)) {
                        writer.name(field_name_str)?;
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
            },
            ChatCompletionState::S2InsideFieldLayer1(field_name) => {
                match field_name.push_event(event, parser, writer) {
                    Err(e) => Err(json_parse_error(format!(
                        "json parser error in field `{:?}`: `{:?}`",
                        field_name,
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
    LogitBias(ValueState),
    Logprobs,
    TopLogprobs,
    MaxTokens,
    N,
    PresencePenalty,
    ResponseFormat,
    Seed,
    ServiceTier,
    Stop(ValueState),
    Stream,
    StreamOptions(StreamOptionsState),
    Temperature,
    TopP,
    Tools,
    ToolChoice(ValueState),
    ParallelToolCalls,
    User,
    FunctionCall(ValueState),
}

impl PushEvent for ChatCompletionField {
    fn push_event<W: Write, F: JsonFeeder>(
        &mut self,
        event: JsonEvent,
        parser: &JsonParser<F>,
        writer: &mut JsonStreamWriter<W>,
    ) -> Result<Poll<()>, std::io::Error> {
        match self {
            ChatCompletionField::Messages => {
                todo!()
            }
            ChatCompletionField::Model => {
                // required
                string!(writer, parser, event);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::FrequencyPenalty => {
                nullable!(event, {
                    writer.null_value()?;
                });
                float!(writer, parser, event, f32);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::LogitBias(inner) => {
                nullable!(event, {
                    writer.null_value()?;
                });
                inner.push_event(event, parser, writer)
            }
            ChatCompletionField::Logprobs => {
                nullable!(event, {
                    writer.null_value()?;
                });
                bool_value!(writer, parser, event);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::TopLogprobs => {
                nullable!(event, {
                    writer.null_value()?;
                });
                int!(writer, parser, event, u8);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::MaxTokens => {
                nullable!(event, {
                    writer.null_value()?;
                });
                int!(writer, parser, event, u32);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::N => {
                nullable!(event, {
                    writer.null_value()?;
                });
                int!(writer, parser, event, u8);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::PresencePenalty => {
                nullable!(event, {
                    writer.null_value()?;
                });
                float!(writer, parser, event, f32);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::ResponseFormat => todo!(),
            ChatCompletionField::Seed => {
                nullable!(event, {
                    writer.null_value()?;
                });
                int!(writer, parser, event, i64);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::ServiceTier => {
                nullable!(event, {
                    writer.null_value()?;
                });
                string!(writer, parser, event);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::Stop(inner) => {
                nullable!(event, {
                    writer.null_value()?;
                });
                inner.push_event(event, parser, writer)
            }
            ChatCompletionField::Stream => {
                nullable!(event, {
                    writer.null_value()?;
                });
                // TODO: add CX to record information
                bool_value!(writer, parser, event);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::StreamOptions(inner) => {
                nullable!(event, {
                    // IMPORTANT: do not write anything about StreamOptions, yet.
                });
                inner.push_event(event, parser, writer)
            }
            ChatCompletionField::Temperature => {
                nullable!(event, {
                    writer.null_value()?;
                });
                float!(writer, parser, event, f32);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::TopP => {
                nullable!(event, {
                    writer.null_value()?;
                });
                float!(writer, parser, event, f32);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::Tools => todo!(),
            ChatCompletionField::ToolChoice(inner) => {
                nullable!(event, {
                    writer.null_value()?;
                });
                inner.push_event(event, parser, writer)
            }
            ChatCompletionField::ParallelToolCalls => {
                nullable!(event, {
                    writer.null_value()?;
                });
                bool_value!(writer, parser, event);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::User => {
                nullable!(event, {
                    writer.null_value()?;
                });
                string!(writer, parser, event);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::FunctionCall(inner) => {
                nullable!(event, {
                    writer.null_value()?;
                });
                inner.push_event(event, parser, writer)
            }
        }
    }
}

#[derive(Debug)]
pub enum ChatCompletionFieldInner {
    Messages,
    ResponseFormat,
    Tools,
}

impl TryFrom<&str> for ChatCompletionField {
    type Error = std::io::Error;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        let output = match value {
            "messages" => ChatCompletionField::Messages,
            "model" => ChatCompletionField::Model,
            "frequency_penalty" => ChatCompletionField::FrequencyPenalty,
            "logit_bias" => ChatCompletionField::LogitBias(ValueState::new()),
            "logprobs" => ChatCompletionField::Logprobs,
            "top_logprobs" => ChatCompletionField::TopLogprobs,
            "max_tokens" => ChatCompletionField::MaxTokens,
            "n" => ChatCompletionField::N,
            "presence_penalty" => ChatCompletionField::PresencePenalty,
            "response_format" => ChatCompletionField::ResponseFormat,
            "seed" => ChatCompletionField::Seed,
            "service_tier" => ChatCompletionField::ServiceTier,
            "stop" => ChatCompletionField::Stop(ValueState::new()),
            "stream" => ChatCompletionField::Stream,
            "stream_options" => ChatCompletionField::StreamOptions(StreamOptionsState::Init),
            "temperature" => ChatCompletionField::Temperature,
            "top_p" => ChatCompletionField::TopP,
            "tools" => ChatCompletionField::Tools,
            "tool_choice" => ChatCompletionField::ToolChoice(ValueState::new()),
            "parallel_tool_calls" => ChatCompletionField::ParallelToolCalls,
            "user" => ChatCompletionField::User,
            "function_call" => ChatCompletionField::FunctionCall(ValueState::new()),
            unknown_field => {
                return Err(json_parse_error(format!("unknown field: {unknown_field}")))
            }
        };
        Ok(output)
    }
}
