use std::task::Poll;

use actson::JsonEvent;
use json_stream_writer::AsyncJsonStreamWriter;
use tokio::io::AsyncWrite;

use crate::{
    expect_event, ignore_fill_input,
    parser::{io::json_parse_error, ParseEvent, PushEventNotify},
};

/// [`openai::types::ChatCompletionStreamOptions`]
#[derive(Debug)]
pub enum StreamOptionsState {
    Init,
    WantField,
    WantBool,
    WantEndObject,
}

impl PushEventNotify for StreamOptionsState {
    type Ctx = ();

    async fn push_event<W: AsyncWrite + Send + Unpin, F: actson::feeder::JsonFeeder>(
        &mut self,
        event: ParseEvent,
        parser: &actson::JsonParser<F>,
        // NOTE: we diliberately write nothing!!
        // We do not write stream options, but write it in the end depending `stream: bool`.
        _writer: &mut AsyncJsonStreamWriter<W>,
        _ctx: &mut Self::Ctx,
    ) -> Result<Poll<()>, std::io::Error> {
        let event = ignore_fill_input!(event);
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

#[cfg(test)]
mod test_stream_options {
    use std::io;

    use actson::{
        feeder::{JsonFeeder as _, SliceJsonFeeder},
        JsonParser,
    };

    use super::*;

    pub async fn test_parse_no_write(
        json_str: &str,
        mut parser: StreamOptionsState,
    ) -> Result<(), io::Error> {
        // dummy writer, since nothing is written.
        let mut output = Vec::new();
        let mut writer = AsyncJsonStreamWriter::new(&mut output);

        let feeder = SliceJsonFeeder::new(json_str.as_bytes());
        let mut json_parser = JsonParser::new(feeder);

        let mut last_push_return = Poll::Pending;
        while let Some(event) = json_parser.next_event().map_err(|e| json_parse_error(e))? {
            match event {
                actson::JsonEvent::NeedMoreInput => unreachable!(),
                _ => {
                    last_push_return = parser
                        .push_event(ParseEvent::Json(event), &json_parser, &mut writer, &mut ())
                        .await?;
                    if matches!(last_push_return, Poll::Ready(())) {
                        if !json_parser.feeder.is_done()
                            || json_parser.next_event().is_ok_and(|s| s.is_some())
                        {
                            return Err(json_parse_error("invalid json, trailing data"));
                        }
                        break;
                    }
                }
            }
        }
        drop(writer);
        drop(output);
        assert_eq!(last_push_return, Poll::Ready(()));
        Ok(())
    }

    #[tokio::test]
    async fn test_stream_options() {
        test_parse_no_write(
            r#"{
                "include_usage": true
            }"#,
            StreamOptionsState::Init,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn test_stream_option_invalid() {
        test_parse_no_write(
            r#"{
                "include_usage": 1
            }"#,
            StreamOptionsState::Init,
        )
        .await
        .unwrap_err();
    }
}
