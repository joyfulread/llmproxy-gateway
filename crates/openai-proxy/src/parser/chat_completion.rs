use std::{fmt::Display, task::Poll};

use actson::{feeder::JsonFeeder, JsonEvent, JsonParser};
use json_stream_writer::AsyncJsonStreamWriter;
use models_list::GPT_MODELS;
use tokio::io::AsyncWrite;

use crate::{
    bool_value, expect_event, float, ignore_fill_input, int, nullable, string,
    tokenizer::TokenCountInfo, upstream::ModelBlackWhiteList,
};

use super::{
    fields::{
        messages::MessagesState, stream_options::StreamOptionsState, value::NullableValueState,
    },
    io::json_parse_error,
    ParseEvent, PushEventNotify,
};

/// [`openai::types::CreateChatCompletionRequest`]
pub enum ChatCompletionState {
    /// before anything
    Init,
    /// inside the first `{` `}` pair
    InsideObject,
    /// encountered a certain field
    InsideField(ChatCompletionField),
    /// finished
    Finished,
}

#[derive(Default)]
pub struct ChatCompletionContext {
    pub model: Option<String>,
    pub stream: Option<bool>, // some and true
    pub messages_count: usize,
    pub token_count_info: Vec<TokenCountInfo>,
    pub(super) model_black_white_list: Option<ModelBlackWhiteList>,
    pub(super) text_bytes: usize, // we limit maximum number of bytes for text
}

impl PushEventNotify for ChatCompletionState {
    type Ctx = ChatCompletionContext;

    async fn push_event<W: AsyncWrite + Unpin + Send, F: JsonFeeder>(
        &mut self,
        event: ParseEvent,
        parser: &mut JsonParser<F>,
        writer: &mut AsyncJsonStreamWriter<W>,
        ctx: &mut Self::Ctx,
    ) -> Result<Poll<()>, std::io::Error> {
        match self {
            ChatCompletionState::Init => {
                let event = ignore_fill_input!(event);
                expect_event!(event, JsonEvent::StartObject);
                *self = ChatCompletionState::InsideObject;
                // write
                writer.begin_object().await?;
                Ok(Poll::Pending)
            }
            ChatCompletionState::InsideObject => {
                let event = ignore_fill_input!(event);
                match event {
                    JsonEvent::FieldName => {
                        let field_name_str = parser.current_str().map_err(json_parse_error)?;
                        let field_name = field_name_str.try_into()?;

                        // IMPORTANT: We give special treatment to StreamOptions
                        if !matches!(field_name, ChatCompletionField::StreamOptions(_)) {
                            writer.name(field_name_str).await?;
                        }
                        *self = ChatCompletionState::InsideField(field_name);
                        Ok(Poll::Pending)
                    }
                    JsonEvent::EndObject => {
                        if ctx.model.is_none() {
                            return Err(json_parse_error("missing `model` field"));
                        }
                        *self = ChatCompletionState::Finished;
                        Ok(Poll::Ready(()))
                    }
                    _ => Err(json_parse_error(format!(
                        "error: expect `{:?}`, got `{:?}`",
                        "JsonEvent::FieldName | JsonEvent::EndObject", event
                    ))),
                }
            }
            ChatCompletionState::InsideField(inner) => {
                match inner.push_event(event, parser, writer, ctx).await {
                    Err(e) => {
                        if let Some(source) = e.into_inner() {
                            Err(json_parse_error(format!(
                                "json parser error in field `{}`: `{}`",
                                inner, source
                            )))
                        } else {
                            Err(json_parse_error(format!(
                                "json parser error in field `{}`",
                                inner,
                            )))
                        }
                    }
                    Ok(Poll::Pending) => Ok(Poll::Pending),
                    Ok(Poll::Ready(())) => {
                        *self = ChatCompletionState::InsideObject;
                        Ok(Poll::Pending)
                    }
                }
            }
            ChatCompletionState::Finished => Ok(Poll::Ready(())),
        }
    }
}

/// [`openai::types::CreateChatCompletionRequest`]
#[derive(Debug)]
pub enum ChatCompletionField {
    Messages(Box<MessagesState>),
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
    type Ctx = ChatCompletionContext;
    async fn push_event<W: AsyncWrite + Unpin + Send, F: JsonFeeder>(
        &mut self,
        event: ParseEvent,
        parser: &mut JsonParser<F>,
        writer: &mut AsyncJsonStreamWriter<W>,
        ctx: &mut Self::Ctx,
    ) -> Result<Poll<()>, std::io::Error> {
        match self {
            ChatCompletionField::Messages(inner) => {
                if ctx.messages_count > 0 {
                    return Err(json_parse_error("duplicate messages field"));
                }
                inner.push_event(event, parser, writer, ctx).await
            }
            ChatCompletionField::LogitBias(inner) => {
                inner.push_event(event, parser, writer, &mut ()).await
            }
            ChatCompletionField::ResponseFormat(inner) => {
                inner.push_event(event, parser, writer, &mut ()).await
            }
            ChatCompletionField::Stop(inner) => {
                inner.push_event(event, parser, writer, &mut ()).await
            }
            ChatCompletionField::Tools(inner) => {
                inner.push_event(event, parser, writer, &mut ()).await
            }
            ChatCompletionField::ToolChoice(inner) => {
                inner.push_event(event, parser, writer, &mut ()).await
            }
            ChatCompletionField::FunctionCall(inner) => {
                inner.push_event(event, parser, writer, &mut ()).await
            }
            ChatCompletionField::StreamOptions(inner) => {
                inner.push_event(event, parser, writer, &mut ()).await
            }
            ChatCompletionField::Model => {
                let event = ignore_fill_input!(event);
                let model = string!(writer, parser, event);
                if !GPT_MODELS.contains(&model) {
                    return Err(json_parse_error("invalid model name"));
                }
                if let Some(bwl) = &ctx.model_black_white_list {
                    match bwl {
                        ModelBlackWhiteList::BlackList(bl) => {
                            if bl.contains(model) {
                                return Err(json_parse_error("model in black list"));
                            }
                        }
                        ModelBlackWhiteList::WhiteList(wl) => {
                            if !wl.contains(model) {
                                return Err(json_parse_error("model not in white list"));
                            }
                        }
                    }
                }
                if ctx.model.replace(model.to_string()).is_some() {
                    return Err(json_parse_error("duplicate model field"));
                }
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::FrequencyPenalty => {
                let event = ignore_fill_input!(event);
                nullable!(event, {
                    writer.null_value().await?;
                });
                float!(writer, parser, event, f32);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::Logprobs => {
                let event = ignore_fill_input!(event);
                nullable!(event, {
                    writer.null_value().await?;
                });
                bool_value!(writer, parser, event);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::TopLogprobs => {
                let event = ignore_fill_input!(event);
                nullable!(event, {
                    writer.null_value().await?;
                });
                int!(writer, parser, event, u8);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::MaxTokens => {
                let event = ignore_fill_input!(event);
                nullable!(event, {
                    writer.null_value().await?;
                });
                int!(writer, parser, event, u32);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::N => {
                let event = ignore_fill_input!(event);
                nullable!(event, {
                    writer.null_value().await?;
                });
                int!(writer, parser, event, u8);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::PresencePenalty => {
                let event = ignore_fill_input!(event);
                nullable!(event, {
                    writer.null_value().await?;
                });
                float!(writer, parser, event, f32);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::Seed => {
                let event = ignore_fill_input!(event);
                nullable!(event, {
                    writer.null_value().await?;
                });
                int!(writer, parser, event, i64);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::ServiceTier => {
                let event = ignore_fill_input!(event);
                nullable!(event, {
                    writer.null_value().await?;
                });
                string!(writer, parser, event);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::Stream => {
                let event = ignore_fill_input!(event);
                nullable!(event, {
                    writer.null_value().await?;
                });
                let stream = bool_value!(writer, parser, event);
                if ctx.stream.replace(stream).is_some() {
                    return Err(json_parse_error("duplicate stream field"));
                }
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::Temperature => {
                let event = ignore_fill_input!(event);
                nullable!(event, {
                    writer.null_value().await?;
                });
                float!(writer, parser, event, f32);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::TopP => {
                let event = ignore_fill_input!(event);
                nullable!(event, {
                    writer.null_value().await?;
                });
                float!(writer, parser, event, f32);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::ParallelToolCalls => {
                let event = ignore_fill_input!(event);
                nullable!(event, {
                    writer.null_value().await?;
                });
                bool_value!(writer, parser, event);
                Ok(Poll::Ready(()))
            }
            ChatCompletionField::User => {
                let event = ignore_fill_input!(event);
                nullable!(event, {
                    writer.null_value().await?;
                });
                string!(writer, parser, event);
                Ok(Poll::Ready(()))
            }
        }
    }
}

impl TryFrom<&str> for ChatCompletionField {
    type Error = std::io::Error;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        let output = match value {
            "messages" => ChatCompletionField::Messages(Box::new(MessagesState::new())),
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

impl Display for ChatCompletionField {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            ChatCompletionField::Messages(_) => "messages",
            ChatCompletionField::Model => "model",
            ChatCompletionField::FrequencyPenalty => "frequency_penalty",
            ChatCompletionField::LogitBias(_) => "logit_bias",
            ChatCompletionField::Logprobs => "logprobs",
            ChatCompletionField::TopLogprobs => "top_logprobs",
            ChatCompletionField::MaxTokens => "max_tokens",
            ChatCompletionField::N => "n",
            ChatCompletionField::PresencePenalty => "presence_penalty",
            ChatCompletionField::ResponseFormat(_) => "response_format",
            ChatCompletionField::Seed => "seed",
            ChatCompletionField::ServiceTier => "service_tier",
            ChatCompletionField::Stop(_) => "stop",
            ChatCompletionField::Stream => "stream",
            ChatCompletionField::StreamOptions(_) => "stream_options",
            ChatCompletionField::Temperature => "temperature",
            ChatCompletionField::TopP => "top_p",
            ChatCompletionField::Tools(_) => "tools",
            ChatCompletionField::ToolChoice(_) => "tool_choice",
            ChatCompletionField::ParallelToolCalls => "parallel_tool_calls",
            ChatCompletionField::User => "user",
            ChatCompletionField::FunctionCall(_) => "function_call",
        };
        f.write_str(name)
    }
}
