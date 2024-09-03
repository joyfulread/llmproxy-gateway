pub mod messages;
pub mod proto;
pub mod stream_options;
pub mod value;

#[cfg(test)]
pub mod test_utils {
    use std::{fmt::Debug, io, task::Poll};

    use crate::parser::{io::json_parse_error, ParseEvent, PushEventNotify};
    use actson::{tokio::AsyncBufReaderJsonFeeder, JsonParser};
    use json_stream_writer::AsyncJsonStreamWriter;
    use serde::de::DeserializeOwned;
    use tokio::io::BufReader;

    pub async fn test_json_parse<T, P>(json: &[u8], parser: P) -> Result<T, io::Error>
    where
        T: DeserializeOwned + Debug,
        P: PushEventNotify,
        P::Ctx: Default,
    {
        let output = json_parse(json, parser).await?;
        let decoded: T = serde_json::from_slice(&output).unwrap();
        Ok(decoded)
    }

    pub async fn json_parse<P>(json: &[u8], mut parser: P) -> Result<Vec<u8>, io::Error>
    where
        P: PushEventNotify,
        P::Ctx: Default,
    {
        let mut output = Vec::new();
        let mut writer = AsyncJsonStreamWriter::new(&mut output);

        // we use a very small buf size for test
        let feeder = AsyncBufReaderJsonFeeder::new(BufReader::with_capacity(8, json));
        let mut json_parser = JsonParser::new(feeder);

        let mut last_push_return = Poll::Pending;
        while let Some(event) = json_parser.next_event().map_err(json_parse_error)? {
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
                }
            }
        }
        writer.finish_document().await?;
        if !matches!(last_push_return, Poll::Ready(())) {
            println!("{}", String::from_utf8_lossy(json));
        }
        Ok(output)
    }
}
