//! Decode Generic Value type
use crate::parser::{io::json_parse_error, ParseEvent, PushEventNotify};
use actson::JsonEvent;
use json_stream_writer::AsyncJsonStreamWriter;
use std::task::Poll;
use tokio::io::AsyncWrite;

// TODO: more testing for this.
#[derive(Debug)]
pub struct NullableValueState {
    stack: usize,
    writing_string: Option<usize>,
}

impl NullableValueState {
    pub fn new() -> Self {
        Self {
            stack: 0,
            writing_string: None,
        }
    }
}

impl PushEventNotify for NullableValueState {
    type Ctx = ();

    async fn push_event<W: AsyncWrite + Send + Unpin, F: actson::feeder::JsonFeeder>(
        &mut self,
        event: ParseEvent,
        parser: &actson::JsonParser<F>,
        writer: &mut AsyncJsonStreamWriter<W>,
        _ctx: &mut Self::Ctx,
    ) -> Result<std::task::Poll<()>, std::io::Error> {
        // JsonParser does all the validation.
        // Se we only need to keep track of the return stack to decide when the current object finishes.
        match event {
            ParseEvent::FillInput => {
                // only do this for StringValue, not FieldName.
                if writer.expects_member_name() {
                    return Ok(Poll::Pending);
                }

                // optimization for writing large string value.
                let Some(buf) = parser.current_str_buffer() else {
                    return Ok(Poll::Pending);
                };

                let received = match self.writing_string.as_mut() {
                    None => {
                        writer.start_string_value_writer().await?;
                        self.writing_string.insert(0)
                    }
                    Some(len) => len,
                };

                if buf.len() > *received {
                    writer.write_string_value_writer(&buf[*received..]).await?;
                    *received = buf.len();
                }
                return Ok(Poll::Pending);
            }
            ParseEvent::Json(JsonEvent::ValueString) => {
                let buf = parser.current_str().map_err(json_parse_error)?.as_bytes();

                let received = match self.writing_string.as_mut() {
                    None => {
                        writer.start_string_value_writer().await?;
                        self.writing_string.insert(0)
                    }
                    Some(len) => len,
                };

                if buf.len() > *received {
                    writer.write_string_value_writer(&buf[*received..]).await?;
                    *received = buf.len();
                }
                writer.finish_string_value_writer().await?;
                self.writing_string = None;
            }
            ParseEvent::Json(JsonEvent::StartObject) => {
                self.stack += 1;
                writer.begin_object().await?;
            }
            ParseEvent::Json(JsonEvent::EndObject) => {
                writer.end_object().await?;
                self.stack -= 1;
            }
            ParseEvent::Json(JsonEvent::StartArray) => {
                self.stack += 1;
                writer.begin_array().await?;
            }
            ParseEvent::Json(JsonEvent::EndArray) => {
                writer.end_array().await?;
                self.stack -= 1;
            }
            ParseEvent::Json(JsonEvent::FieldName) => {
                let field_name = parser.current_str().map_err(json_parse_error)?;
                writer.name(field_name).await?;
            }
            ParseEvent::Json(JsonEvent::ValueInt) => {
                let value: i64 = parser.current_int().map_err(json_parse_error)?;
                writer.number_value(value).await?;
            }
            ParseEvent::Json(JsonEvent::ValueFloat) => {
                let value: f64 = parser.current_float().map_err(json_parse_error)?;
                writer
                    .fp_number_value(value)
                    .await
                    .map_err(json_parse_error)?;
            }
            ParseEvent::Json(JsonEvent::ValueTrue) => {
                writer.bool_value(true).await?;
            }
            ParseEvent::Json(JsonEvent::ValueFalse) => {
                writer.bool_value(false).await?;
            }
            ParseEvent::Json(JsonEvent::ValueNull) => {
                writer.null_value().await?;
            }
            ParseEvent::Json(JsonEvent::NeedMoreInput) => unreachable!(),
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
