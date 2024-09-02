//! Decode Generic Value type
use crate::{
    parser::{io::json_parse_error, PushEvent},
    string_value,
};
use actson::JsonEvent;
use std::task::Poll;
use struson::writer::async_stream_writer::AsyncJsonStreamWriter;
use tokio::io::AsyncWrite;

#[derive(Debug)]
pub struct NullableValueState {
    stack: usize,
}

impl NullableValueState {
    pub fn new() -> Self {
        Self { stack: 0 }
    }
}

impl PushEvent for NullableValueState {
    async fn push_event<W: AsyncWrite + Send + Unpin, F: actson::feeder::JsonFeeder>(
        &mut self,
        event: actson::JsonEvent,
        parser: &actson::JsonParser<F>,
        writer: &mut AsyncJsonStreamWriter<W>,
    ) -> Result<std::task::Poll<()>, std::io::Error> {
        // JsonParser does all the validation.
        // Se we only need to keep track of the return stack to decide when the current object finishes.
        match event {
            JsonEvent::StartObject => {
                self.stack += 1;
                writer.begin_object().await?;
            }
            JsonEvent::EndObject => {
                writer.end_object().await?;
                self.stack -= 1;
            }
            JsonEvent::StartArray => {
                self.stack += 1;
                writer.begin_array().await?;
            }
            JsonEvent::EndArray => {
                writer.end_array().await?;
                self.stack -= 1;
            }
            JsonEvent::FieldName => {
                let field_name = parser.current_str().map_err(json_parse_error)?;
                writer.name(field_name).await?;
            }
            JsonEvent::ValueString => {
                let value = parser.current_str().map_err(json_parse_error)?;
                string_value!(writer, value);
            }
            JsonEvent::ValueInt => {
                let value: i64 = parser.current_int().map_err(json_parse_error)?;
                writer.number_value(value).await?;
            }
            JsonEvent::ValueFloat => {
                let value: f64 = parser.current_float().map_err(json_parse_error)?;
                writer
                    .fp_number_value(value)
                    .await
                    .map_err(json_parse_error)?;
            }
            JsonEvent::ValueTrue => {
                writer.bool_value(true).await?;
            }
            JsonEvent::ValueFalse => {
                writer.bool_value(false).await?;
            }
            JsonEvent::ValueNull => {
                writer.null_value().await?;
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
    use serde::{Deserialize, Serialize};

    use crate::parser::fields::{
        test_utils::{json_str_parse, test_json_str_parse},
        value::NullableValueState,
    };

    #[tokio::test]
    async fn test_parse_str() {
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
            NullableValueState::new(),
        )
        .await
        .unwrap();
        assert_eq!(option, parsed);
    }

    #[tokio::test]
    async fn test_parse_empty() {
        assert_eq!(
            json_str_parse(r#"{}"#, NullableValueState::new())
                .await
                .unwrap(),
            b"{}"
        );
    }

    #[tokio::test]
    async fn test_parse_empty_arr() {
        assert_eq!(
            json_str_parse(r#"[]"#, NullableValueState::new())
                .await
                .unwrap(),
            b"[]"
        );
    }

    #[tokio::test]
    async fn test_parse_single_value() {
        #[derive(Deserialize, Serialize, PartialEq, Debug)]
        struct Test {
            name: String,
        }
        let original = Test {
            name: "hello\nworld".into(),
        };
        let output = json_str_parse(
            &serde_json::to_string(&original).unwrap(),
            NullableValueState::new(),
        )
        .await
        .unwrap();
        let parsed: Test = serde_json::from_slice(&output).unwrap();
        assert_eq!(original, parsed);
    }

    #[tokio::test]
    async fn test_parse_single_null() {
        assert_eq!(
            json_str_parse("null", NullableValueState::new())
                .await
                .unwrap(),
            b"null"
        );
    }

    #[tokio::test]
    async fn test_parse_invalid() {
        json_str_parse(
            r#"{
                "type": "function",
                "function": {
                    "name": "function-name"
                }
            "#,
            NullableValueState::new(),
        )
        .await
        .unwrap_err();
    }

    #[tokio::test]
    async fn test_parse_invalid2() {
        json_str_parse(r#"{}{}"#, NullableValueState::new())
            .await
            .unwrap_err();
    }

    #[tokio::test]
    async fn test_parse_invalid3() {
        json_str_parse(
            r#"{
                "type": "func,
                "function": {
                    "name": "function-name"
                }
            "#,
            NullableValueState::new(),
        )
        .await
        .unwrap_err();
    }
}
