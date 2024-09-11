pub mod messages;
pub mod proto;
pub mod stream_options;
pub mod utf8;
pub mod value;

#[cfg(test)]
pub mod test_utils {
    use std::{fmt::Debug, future::Future, io, task::Poll};

    use crate::parser::{io::json_parse_error, ParseEvent, PushEventNotify};
    use actson::{options::JsonParserOptionsBuilder, tokio::AsyncBufReaderJsonFeeder, JsonParser};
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

    pub async fn json_parse<P>(json: &[u8], parser: P) -> Result<Vec<u8>, io::Error>
    where
        P: PushEventNotify,
        P::Ctx: Default,
    {
        json_parse_inner(json, parser, |writer| async {
            writer.finish_document().await
        })
        .await
    }

    pub async fn json_parse_inner<P, CB, Fut>(
        json: &[u8],
        mut parser: P,
        post_parse: CB,
    ) -> Result<Vec<u8>, io::Error>
    where
        P: PushEventNotify,
        P::Ctx: Default,
        CB: Fn(AsyncJsonStreamWriter<Vec<u8>>) -> Fut,
        Fut: Future<Output = std::io::Result<Vec<u8>>>,
    {
        let mut writer = AsyncJsonStreamWriter::new(Vec::new());

        // we use a very small buf size for test
        let feeder = AsyncBufReaderJsonFeeder::new(BufReader::with_capacity(8, json));
        const MAX_DEPTH: usize = 512;
        let mut json_parser = JsonParser::new_with_options(
            feeder,
            JsonParserOptionsBuilder::default()
                .with_max_depth(MAX_DEPTH)
                .with_streaming(false)
                .build(),
        );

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
                            &mut json_parser,
                            &mut writer,
                            &mut Default::default(),
                        )
                        .await?;
                }
                _ => {
                    last_push_return = parser
                        .push_event(
                            ParseEvent::Json(event),
                            &mut json_parser,
                            &mut writer,
                            &mut Default::default(),
                        )
                        .await?;
                }
            }
        }
        assert_eq!(last_push_return, Poll::Ready(()));
        post_parse(writer).await
    }
}
