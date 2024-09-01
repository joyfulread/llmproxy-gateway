use std::task::Poll;

use actson::JsonEvent;
use struson::writer::JsonWriter as _;

use crate::parser::{io::json_parse_error, PushEvent};

/// [`openai::types::Stop`]
#[derive(Debug)]
pub enum StopState {
    Init, // either string or array of strings
    Array(usize),
}

impl PushEvent for StopState {
    fn push_event<W: std::io::Write, F: actson::feeder::JsonFeeder>(
        &mut self,
        event: actson::JsonEvent,
        parser: &actson::JsonParser<F>,
        writer: &mut struson::writer::JsonStreamWriter<W>,
    ) -> Result<Poll<()>, std::io::Error> {
        match self {
            StopState::Init => {
                match event {
                    JsonEvent::StartArray => {
                        writer.begin_array().map_err(json_parse_error)?;
                        *self = StopState::Array(0);
                        Ok(Poll::Pending)
                    }
                    JsonEvent::ValueString => {
                        // Directly encountering a string,
                        // dismissing `array` case.
                        let string = parser.current_str().map_err(json_parse_error)?;
                        writer.string_value(string).map_err(json_parse_error)?;
                        Ok(Poll::Ready(()))
                    }
                    _ => Err(json_parse_error(format!(
                        "error in `stop`: expecting {:?}, got `{:?}`",
                        "start-array or string", event
                    ))),
                }
            }
            StopState::Array(len) => match event {
                JsonEvent::EndArray => {
                    if *len == 0 {
                        return Err(json_parse_error("stop sequences cannot be empty"));
                    }
                    writer.end_array().map_err(json_parse_error)?;
                    Ok(Poll::Ready(()))
                }
                JsonEvent::ValueString => {
                    if *len == 4 {
                        return Err(json_parse_error("stop sequences cannot be more than 4"));
                    }
                    let string = parser.current_str().map_err(json_parse_error)?;
                    writer.string_value(string).map_err(json_parse_error)?;
                    *len += 1;
                    Ok(Poll::Pending)
                }
                _ => Err(json_parse_error(format!(
                    "error in `stop`: expecting {:?}, got `{:?}`",
                    "end-array or string", event
                ))),
            },
        }
    }
}

#[cfg(test)]
mod test_stop {
    use crate::parser::fields::test_utils::test_json_parse_impl;

    use super::StopState;

    #[test]
    fn test_stop_string() {
        let stop = openai::types::Stop::String("stop".into());
        let parsed = test_json_parse_impl(&stop, StopState::Init).unwrap();
        assert_eq!(stop, parsed);
    }

    #[test]
    fn test_stop_string_array() {
        let stop = openai::types::Stop::StringArray(vec![
            "stop1".into(),
            "stop2".into(),
            "stop3".into(),
            "stop4".into(),
        ]);
        let parsed = test_json_parse_impl(&stop, StopState::Init).unwrap();
        assert_eq!(stop, parsed);
    }

    #[test]
    fn test_stop_string_array_too_long() {
        let stop = openai::types::Stop::StringArray(vec![
            "stop1".into(),
            "stop2".into(),
            "stop3".into(),
            "stop4".into(),
            "stop5".into(),
        ]);
        assert!(test_json_parse_impl(&stop, StopState::Init)
            .unwrap_err()
            .to_string()
            .contains("stop sequences cannot be more than 4"));
    }

    #[test]
    fn test_stop_string_array_too_short() {
        let stop = openai::types::Stop::StringArray(vec![]);
        assert!(test_json_parse_impl(&stop, StopState::Init)
            .unwrap_err()
            .to_string()
            .contains("stop sequences cannot be empty"));
    }
}
