use std::task::Poll;

use actson::JsonEvent;
use struson::writer::JsonWriter as _;

use crate::{
    expect_event,
    parser::{io::json_parse_error, PushEvent},
};

use super::value::ValueState;

/// [`openai::types::CreateChatCompletionRequest::logit_bias`]
#[derive(Debug)]
pub enum LogitBiasState {
    Init, // either string or array of strings
    WantingKey,
    WantingValue(ValueState),
}

impl PushEvent for LogitBiasState {
    fn push_event<W: std::io::Write, F: actson::feeder::JsonFeeder>(
        &mut self,
        event: JsonEvent,
        parser: &actson::JsonParser<F>,
        writer: &mut struson::writer::JsonStreamWriter<W>,
    ) -> Result<Poll<()>, std::io::Error> {
        match self {
            LogitBiasState::Init => {
                expect_event!(event, JsonEvent::StartObject);
                writer.begin_object()?;
                *self = LogitBiasState::WantingKey;
                Ok(Poll::Pending)
            }
            LogitBiasState::WantingKey => match event {
                JsonEvent::EndObject => {
                    writer.end_object()?;
                    Ok(Poll::Ready(()))
                }
                JsonEvent::FieldName => {
                    let key = parser.current_str().map_err(json_parse_error)?;
                    writer.name(key)?;
                    *self = LogitBiasState::WantingValue(ValueState::new());
                    Ok(Poll::Pending)
                }
                _ => Err(json_parse_error(
                    "internal error: wrong json event, expecting field or end-object",
                )),
            },
            LogitBiasState::WantingValue(inner) => {
                if let Poll::Ready(_) = inner.push_event(event, parser, writer)? {
                    *self = LogitBiasState::WantingKey;
                }
                Ok(Poll::Pending)
            }
        }
    }
}

#[cfg(test)]
mod test_logit_bias {
    use std::collections::HashMap;

    use crate::parser::fields::{
        logit_bias::LogitBiasState,
        test_utils::{json_str_parse, test_json_str_parse},
    };

    #[test]
    fn test_empty_dict() {
        let map: HashMap<String, String> = HashMap::new();
        let parsed = test_json_str_parse(r#"{}"#, LogitBiasState::Init).unwrap();
        assert_eq!(map, parsed);
    }

    #[test]
    fn test_string_dict() {
        let map = HashMap::from([
            ("a".to_string(), "a".to_string()),
            ("b".to_string(), "b".to_string()),
        ]);
        let parsed = test_json_str_parse(
            r#"{
                "a": "a",
                "b": "b"
            }"#,
            LogitBiasState::Init,
        )
        .unwrap();
        assert_eq!(map, parsed);
    }

    #[test]
    fn test_array_invalid() {
        json_str_parse(r#"[]"#, LogitBiasState::Init).unwrap_err();
    }
}
