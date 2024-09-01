use std::task::Poll;

use actson::JsonEvent;

use crate::{
    expect_event,
    parser::{io::json_parse_error, PushEvent},
};

/// [`openai::types::ChatCompletionStreamOptions`]
#[derive(Debug)]
pub enum StreamOptionsState {
    Init,
    WantField,
    WantBool,
    WantEndObject,
}

impl PushEvent for StreamOptionsState {
    fn push_event<W: std::io::Write, F: actson::feeder::JsonFeeder>(
        &mut self,
        event: JsonEvent,
        parser: &actson::JsonParser<F>,
        // NOTE: we diliberately write nothing!!
        // We do not write stream options, but write it in the end depending `stream: bool`.
        _writer: &mut struson::writer::JsonStreamWriter<W>,
    ) -> Result<Poll<()>, std::io::Error> {
        match self {
            Self::Init => {
                expect_event!(event, JsonEvent::StartObject);
                *self = StreamOptionsState::WantField;
                Ok(Poll::Pending)
            }
            Self::WantField => {
                expect_event!(event, JsonEvent::FieldName);
                if parser.current_str().map_err(json_parse_error)? != "include_usage" {
                    return Err(json_parse_error(
                        "expect `include_usage` for stream options",
                    ));
                }
                *self = Self::WantBool;
                Ok(Poll::Pending)
            }
            Self::WantBool => {
                expect_event!(event, JsonEvent::ValueTrue | JsonEvent::ValueFalse);
                *self = Self::WantEndObject;
                Ok(Poll::Pending)
            }
            Self::WantEndObject => {
                expect_event!(event, JsonEvent::EndObject);
                Ok(Poll::Ready(()))
            }
        }
    }
}
