//! Decode Generic Value type

use std::task::Poll;

use actson::JsonEvent;
use struson::writer::JsonWriter;

use crate::parser::{io::json_parse_error, PushEvent};
#[derive(Debug)]
pub struct ValueState {
    stack: usize,
}

impl ValueState {
    pub fn new() -> Self {
        Self { stack: 0 }
    }
}

impl PushEvent for ValueState {
    fn push_event<W: std::io::Write, F: actson::feeder::JsonFeeder>(
        &mut self,
        event: actson::JsonEvent,
        parser: &actson::JsonParser<F>,
        writer: &mut struson::writer::JsonStreamWriter<W>,
    ) -> Result<std::task::Poll<()>, std::io::Error> {
        // JsonParser does all the validation.
        // Se we only need to keep track of the return stack to decide when the current object finishes.
        match event {
            JsonEvent::StartObject => {
                self.stack += 1;
                writer.begin_object()?;
            }
            JsonEvent::EndObject => {
                writer.end_object()?;
                self.stack -= 1;
            }
            JsonEvent::StartArray => {
                self.stack += 1;
                writer.begin_array()?;
            }
            JsonEvent::EndArray => {
                writer.end_array()?;
                self.stack -= 1;
            }
            JsonEvent::FieldName => {
                let field_name = parser.current_str().map_err(json_parse_error)?;
                writer.name(field_name)?;
            }
            JsonEvent::ValueString => {
                let value = parser.current_str().map_err(json_parse_error)?;
                writer.string_value(value)?;
            }
            JsonEvent::ValueInt => {
                let value: i64 = parser.current_int().map_err(json_parse_error)?;
                writer.number_value(value)?;
            }
            JsonEvent::ValueFloat => {
                let value: f64 = parser.current_float().map_err(json_parse_error)?;
                writer.fp_number_value(value).map_err(json_parse_error)?;
            }
            JsonEvent::ValueTrue => {
                writer.bool_value(true)?;
            }
            JsonEvent::ValueFalse => {
                writer.bool_value(false)?;
            }
            JsonEvent::ValueNull => {
                writer.null_value()?;
            }
            _ => unreachable!(),
        }
        if self.stack == 0 {
            Ok(Poll::Ready(()))
        } else {
            Ok(Poll::Pending)
        }
    }
}

#[cfg(test)]
mod test_value {
    use openai::types::{ChatCompletionToolChoiceOption, ChatCompletionToolType, FunctionName};

    use crate::parser::fields::{
        test_utils::{json_str_parse, test_json_str_parse},
        value::ValueState,
    };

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
            ValueState::new(),
        )
        .unwrap();
        assert_eq!(option, parsed);
    }

    #[test]
    fn test_parse_empty() {
        assert_eq!(json_str_parse(r#"{}"#, ValueState::new()).unwrap(), b"{}");
    }

    #[test]
    fn test_parse_empty_arr() {
        assert_eq!(json_str_parse(r#"[]"#, ValueState::new()).unwrap(), b"[]");
    }

    #[test]
    fn test_parse_single_value() {
        assert_eq!(
            json_str_parse("\"hello\"", ValueState::new()).unwrap(),
            b"\"hello\""
        );
    }

    #[test]
    fn test_parse_single_null() {
        assert_eq!(json_str_parse("null", ValueState::new()).unwrap(), b"null");
    }

    #[test]
    fn test_parse_invalid() {
        json_str_parse(
            r#"{
                "type": "function",
                "function": {
                    "name": "function-name"
                }
            "#,
            ValueState::new(),
        )
        .unwrap_err();
    }

    #[test]
    fn test_parse_invalid2() {
        json_str_parse(r#"{}{}"#, ValueState::new()).unwrap_err();
    }

    #[test]
    fn test_parse_invalid3() {
        json_str_parse(
            r#"{
                "type": "func,
                "function": {
                    "name": "function-name"
                }
            "#,
            ValueState::new(),
        )
        .unwrap_err();
    }
}
