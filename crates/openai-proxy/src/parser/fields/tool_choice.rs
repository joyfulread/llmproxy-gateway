use std::task::Poll;

use actson::JsonEvent;
use struson::writer::JsonWriter as _;

use crate::{
    expect_event,
    parser::{io::json_parse_error, PushEvent},
    string,
};

/// [`openai::types::ChatCompletionToolChoiceOption`]
#[derive(Debug)]
pub enum ToolChoiceState {
    Init, // either string or function object
    NamedToolChoice(NamedToolChoiceState),
}

impl PushEvent for ToolChoiceState {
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
                    if !matches!(string, "none" | "auto" | "required") {
                        return Err(json_parse_error(
                            "tool_choice must be `none`, `auto`, `required` or specify a function",
                        ));
                    }
                    writer.string_value(string).map_err(json_parse_error)?;
                    Ok(Poll::Ready(()))
                }
                JsonEvent::StartObject => {
                    *self = Self::NamedToolChoice(NamedToolChoiceState {
                        tool_type_filled: false,
                        function_filled: false,
                        state: NamedToolChoiceStateInner::Base,
                    });
                    writer.begin_object().map_err(json_parse_error)?;
                    return Ok(Poll::Pending);
                }
                _ => {
                    return Err(json_parse_error(format!(
                        "error in `tool_choice`: expecting `{:?}`, got `{:?}`",
                        "start-object or string", event
                    )));
                }
            },
            Self::NamedToolChoice(inner) => inner.push_event(event, parser, writer),
        }
    }
}

/// [`openai::types::ChatCompletionNamedToolChoice`]
#[derive(Debug)]
pub struct NamedToolChoiceState {
    tool_type_filled: bool,
    function_filled: bool,
    state: NamedToolChoiceStateInner,
}

#[derive(Debug)]
pub enum NamedToolChoiceStateInner {
    Base,
    WantingToolType,
    WantingFunctionName(FunctionNameState),
}

impl PushEvent for NamedToolChoiceState {
    fn push_event<W: std::io::Write, F: actson::feeder::JsonFeeder>(
        &mut self,
        event: JsonEvent,
        parser: &actson::JsonParser<F>,
        writer: &mut struson::writer::JsonStreamWriter<W>,
    ) -> Result<Poll<()>, std::io::Error> {
        match &mut self.state {
            NamedToolChoiceStateInner::Base => match event {
                JsonEvent::FieldName => {
                    let field_name = parser.current_str().map_err(json_parse_error)?;
                    match field_name {
                        "type" => self.state = NamedToolChoiceStateInner::WantingToolType,
                        "function" => {
                            self.state = NamedToolChoiceStateInner::WantingFunctionName(
                                FunctionNameState::Init,
                            )
                        }
                        _ => {
                            return Err(json_parse_error(format!(
                                "unexpected field `{field_name}` in named tool_choice"
                            )))
                        }
                    }
                    writer.name(field_name)?;
                    Ok(Poll::Pending)
                }
                JsonEvent::EndObject => {
                    if !self.tool_type_filled {
                        return Err(json_parse_error(
                            "missing requied field `type` in named tool_choice",
                        ));
                    }
                    if !self.function_filled {
                        return Err(json_parse_error(
                            "missing requied field `function` in named tool_choice",
                        ));
                    }
                    writer.end_object()?;
                    Ok(Poll::Ready(()))
                }
                e => Err(json_parse_error(format!(
                    "expecting field-name or end-object in named tool_choice, got {e:?}"
                ))),
            },
            NamedToolChoiceStateInner::WantingToolType => {
                expect_event!(event, JsonEvent::ValueString);
                let tool_type = parser.current_str().map_err(json_parse_error)?;

                if tool_type != "function" {
                    return Err(json_parse_error("tool type must be `function`"));
                }

                writer.string_value(tool_type).map_err(json_parse_error)?;

                self.tool_type_filled = true;
                self.state = NamedToolChoiceStateInner::Base;
                Ok(Poll::Pending)
            }
            NamedToolChoiceStateInner::WantingFunctionName(inner) => {
                if let Poll::Pending = inner.push_event(event, parser, writer)? {
                    return Ok(Poll::Pending);
                }
                self.function_filled = true;
                self.state = NamedToolChoiceStateInner::Base;
                Ok(Poll::Pending)
            }
        }
    }
}

#[derive(Debug)]
pub enum FunctionNameState {
    Init,
    WantingFunctionFieldName,
    WantingFunctionName,
    WantingFunctionEndObject,
}

impl PushEvent for FunctionNameState {
    fn push_event<W: std::io::Write, F: actson::feeder::JsonFeeder>(
        &mut self,
        event: JsonEvent,
        parser: &actson::JsonParser<F>,
        writer: &mut struson::writer::JsonStreamWriter<W>,
    ) -> Result<Poll<()>, std::io::Error> {
        match self {
            FunctionNameState::Init => {
                expect_event!(event, JsonEvent::StartObject);
                *self = FunctionNameState::WantingFunctionFieldName;
                writer.begin_object()?;
                Ok(Poll::Pending)
            }
            FunctionNameState::WantingFunctionFieldName => {
                expect_event!(event, JsonEvent::FieldName);
                let field_name = parser.current_str().map_err(json_parse_error)?;
                if !matches!(field_name, "name") {
                    return Err(json_parse_error("unexpected field in named tool_choice"));
                }
                *self = FunctionNameState::WantingFunctionName;
                writer.name("name")?;
                Ok(Poll::Pending)
            }
            FunctionNameState::WantingFunctionName => {
                string!(writer, parser, event);
                *self = FunctionNameState::WantingFunctionEndObject;
                Ok(Poll::Pending)
            }
            FunctionNameState::WantingFunctionEndObject => {
                expect_event!(event, JsonEvent::EndObject);
                writer.end_object()?;
                Ok(Poll::Ready(()))
            }
        }
    }
}

#[cfg(test)]
mod test_tool_choice {
    use super::ToolChoiceState;
    use crate::parser::fields::test_utils::{test_json_parse_impl, test_json_str_parse};
    use openai::types::{ChatCompletionToolChoiceOption, ChatCompletionToolType, FunctionName};

    #[test]
    fn test_none() {
        let option = ChatCompletionToolChoiceOption::None;
        let parsed = test_json_parse_impl(&option, ToolChoiceState::Init).unwrap();
        assert_eq!(option, parsed);
    }

    #[test]
    fn test_auto() {
        let option = ChatCompletionToolChoiceOption::Auto;
        let parsed = test_json_parse_impl(&option, ToolChoiceState::Init).unwrap();
        assert_eq!(option, parsed);
    }

    #[test]
    fn test_required() {
        let option = ChatCompletionToolChoiceOption::Required;
        let parsed = test_json_parse_impl(&option, ToolChoiceState::Init).unwrap();
        assert_eq!(option, parsed);
    }

    #[test]
    fn test_auto_str() {
        let option = ChatCompletionToolChoiceOption::Auto;
        let parsed = test_json_str_parse("\"auto\"", ToolChoiceState::Init).unwrap();
        assert_eq!(option, parsed);
    }

    #[test]
    fn test_unknown_choice() {
        let parsed: Result<ChatCompletionToolChoiceOption, _> =
            test_json_str_parse("\"unknown\"", ToolChoiceState::Init);
        parsed
            .unwrap_err()
            .to_string()
            .contains("tool_choice must be `none`, `auto`, `required` or specify a function");
    }

    #[test]
    fn test_named() {
        let option =
            ChatCompletionToolChoiceOption::Named(openai::types::ChatCompletionNamedToolChoice {
                r#type: ChatCompletionToolType::Function,
                function: FunctionName {
                    name: "function-name".into(),
                },
            });
        let parsed = test_json_parse_impl(&option, ToolChoiceState::Init).unwrap();
        assert_eq!(option, parsed);
    }

    #[test]
    fn test_parse_str() {
        let option =
            ChatCompletionToolChoiceOption::Named(openai::types::ChatCompletionNamedToolChoice {
                r#type: ChatCompletionToolType::Function,
                function: FunctionName {
                    name: "function-name".into(),
                },
            });
        let parsed = test_json_str_parse(
            r#"{
                "type": "function",
                "function": {
                    "name": "function-name"
                }
            }"#,
            ToolChoiceState::Init,
        )
        .unwrap();
        assert_eq!(option, parsed);
    }

    #[test]
    fn test_unexpected_field() {
        let parsed: Result<ChatCompletionToolChoiceOption, _> = test_json_str_parse(
            r#"{
                "type": "function",
                "functions": {
                    "name": "function-name"
                }
            }"#,
            ToolChoiceState::Init,
        );
        assert!(parsed
            .unwrap_err()
            .to_string()
            .contains("unexpected field `functions` in named tool_choice"));
    }

    #[test]
    fn test_wrong_tool_type() {
        let parsed: Result<ChatCompletionToolChoiceOption, _> = test_json_str_parse(
            r#"{
                "type": "functions",
                "function": {
                    "name": "function-name"
                }
            }"#,
            ToolChoiceState::Init,
        );
        assert!(parsed
            .unwrap_err()
            .to_string()
            .contains("tool type must be `function`"));
    }

    #[test]
    fn test_missing_tool_field() {
        let parsed: Result<ChatCompletionToolChoiceOption, _> = test_json_str_parse(
            r#"{
                "function": {
                    "name": "function-name"
                }
            }"#,
            ToolChoiceState::Init,
        );
        assert!(parsed
            .unwrap_err()
            .to_string()
            .contains("missing requied field `type` in named tool_choice"));
    }

    #[test]
    fn test_missing_function_field() {
        let parsed: Result<ChatCompletionToolChoiceOption, _> = test_json_str_parse(
            r#"{
                "type": "function"
            }"#,
            ToolChoiceState::Init,
        );
        assert!(parsed
            .unwrap_err()
            .to_string()
            .contains("missing requied field `function` in named tool_choice"));
    }
}
