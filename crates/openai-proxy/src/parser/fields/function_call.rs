use std::task::Poll;

use actson::JsonEvent;
use struson::writer::JsonWriter as _;

use crate::parser::{io::json_parse_error, PushEvent};

use super::tool_choice::FunctionNameState;

/// [`openai::types::ChatCompletionFunctionCall`]
#[derive(Debug)]
pub enum FunctionCallState {
    Init, // either string or function object
    Name(FunctionNameState),
}

impl PushEvent for FunctionCallState {
    fn push_event<W: std::io::Write, F: actson::feeder::JsonFeeder>(
        &mut self,
        event: JsonEvent,
        parser: &actson::JsonParser<F>,
        writer: &mut struson::writer::JsonStreamWriter<W>,
    ) -> Result<Poll<()>, std::io::Error> {
        match self {
            Self::Init => match event {
                JsonEvent::ValueString => {
                    let string = parser.current_str().map_err(json_parse_error)?;
                    if !matches!(string, "none" | "auto") {
                        return Err(json_parse_error(
                            "function_call must be `none`, `auto`, or specify a function",
                        ));
                    }
                    writer.string_value(string).map_err(json_parse_error)?;
                    Ok(Poll::Ready(()))
                }
                JsonEvent::StartObject => {
                    writer.begin_object().map_err(json_parse_error)?;
                    // skipping Init
                    *self = Self::Name(FunctionNameState::WantingFunctionFieldName);
                    return Ok(Poll::Pending);
                }
                _ => {
                    return Err(json_parse_error(format!(
                        "error in `tool_choice`: expecting {:?}, got `{:?}`",
                        "start-object or string", event
                    )));
                }
            },
            Self::Name(inner) => inner.push_event(event, parser, writer),
        }
    }
}

#[cfg(test)]
mod test_tool_choice {
    use super::FunctionCallState;
    use crate::parser::fields::test_utils::test_json_parse_impl;
    use openai::types::ChatCompletionFunctionCall;

    #[test]
    fn test_none() {
        let option = ChatCompletionFunctionCall::None;
        let parsed = test_json_parse_impl(&option, FunctionCallState::Init).unwrap();
        assert_eq!(option, parsed);
    }

    #[test]
    fn test_auto() {
        let option = ChatCompletionFunctionCall::Auto;
        let parsed = test_json_parse_impl(&option, FunctionCallState::Init).unwrap();
        assert_eq!(option, parsed);
    }

    #[test]
    fn test_named() {
        let option = ChatCompletionFunctionCall::Function {
            name: "function-name".into(),
        };
        let parsed = test_json_parse_impl(&option, FunctionCallState::Init).unwrap();
        assert_eq!(option, parsed);
    }
}
