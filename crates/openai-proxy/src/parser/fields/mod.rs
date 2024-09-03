pub mod chat_completion;
pub mod messages;
pub mod stream_options;
pub mod value;

#[cfg(test)]
pub mod test_utils {
    use std::{fmt::Debug, io, task::Poll};

    use crate::parser::{io::json_parse_error, ParseEvent, PushEventNotify};
    use actson::{feeder::JsonFeeder, tokio::AsyncBufReaderJsonFeeder, JsonParser};
    use json_stream_writer::AsyncJsonStreamWriter;
    use serde::{de::DeserializeOwned, Serialize};
    use tokio::io::BufReader;

    pub async fn test_json_parse_impl<T, P>(data: &T, parser: P) -> Result<T, io::Error>
    where
        T: Serialize + DeserializeOwned + Debug,
        P: PushEventNotify,
        P::Ctx: Default,
    {
        let json_str = serde_json::to_string(data).unwrap();
        test_json_str_parse(&json_str, parser).await
    }

    pub async fn test_json_str_parse<T, P>(json_str: &str, parser: P) -> Result<T, io::Error>
    where
        T: DeserializeOwned + Debug,
        P: PushEventNotify,
        P::Ctx: Default,
    {
        let output = json_str_parse(json_str, parser).await?;
        let decoded: T = serde_json::from_slice(&output).unwrap();
        Ok(decoded)
    }

    pub async fn json_str_parse<P>(json_str: &str, mut parser: P) -> Result<Vec<u8>, io::Error>
    where
        P: PushEventNotify,
        P::Ctx: Default,
    {
        let mut output = Vec::new();
        let mut writer = AsyncJsonStreamWriter::new(&mut output);

        // we use a very small buf size for test
        let feeder =
            AsyncBufReaderJsonFeeder::new(BufReader::with_capacity(8, json_str.as_bytes()));
        let mut json_parser = JsonParser::new(feeder);

        let mut last_push_return = Poll::Pending;
        while let Some(event) = json_parser.next_event().map_err(|e| json_parse_error(e))? {
            match event {
                actson::JsonEvent::NeedMoreInput => {
                    json_parser
                        .feeder
                        .fill_buf()
                        .await
                        .map_err(json_parse_error)?;
                    last_push_return = parser
                        .push_event(
                            ParseEvent::FillInput,
                            &json_parser,
                            &mut writer,
                            &mut Default::default(),
                        )
                        .await?;
                }
                _ => {
                    last_push_return = parser
                        .push_event(
                            ParseEvent::Json(event),
                            &json_parser,
                            &mut writer,
                            &mut Default::default(),
                        )
                        .await?;
                    if matches!(last_push_return, Poll::Ready(())) {
                        if !json_parser.next_event().is_ok_and(|s| s.is_some()) {
                            return Err(json_parse_error("invalid json, unfinished events"));
                        }
                        // need to poll once more for feeder to know it's done.
                        // TODO: figure out why.
                        let _ = json_parser.feeder.fill_buf().await;
                        if !json_parser.feeder.is_done() {
                            return Err(json_parse_error("invalid json, trailing data"));
                        }
                        break;
                    }
                }
            }
        }
        writer.finish_document().await?;
        assert_eq!(last_push_return, Poll::Ready(()));
        Ok(output)
    }
}
