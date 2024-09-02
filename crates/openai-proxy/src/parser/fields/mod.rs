pub mod chat_completion;
pub mod messages;
pub mod stream_options;
pub mod value;

#[cfg(test)]
pub mod test_utils {
    use std::{fmt::Debug, io, task::Poll};

    use crate::parser::{io::json_parse_error, PushEvent};
    use actson::{
        feeder::{JsonFeeder, SliceJsonFeeder},
        JsonParser,
    };
    use serde::{de::DeserializeOwned, Serialize};
    use struson::writer::async_stream_writer::AsyncJsonStreamWriter;

    pub async fn test_json_parse_impl<T, P>(data: &T, parser: P) -> Result<T, io::Error>
    where
        T: Serialize + DeserializeOwned + Debug,
        P: PushEvent,
    {
        let json_str = serde_json::to_string(data).unwrap();
        test_json_str_parse(&json_str, parser).await
    }

    pub async fn test_json_str_parse<T, P>(json_str: &str, parser: P) -> Result<T, io::Error>
    where
        T: DeserializeOwned + Debug,
        P: PushEvent,
    {
        let output = json_str_parse(json_str, parser).await?;
        let decoded: T = serde_json::from_slice(&output).unwrap();
        Ok(decoded)
    }

    pub async fn json_str_parse<P>(json_str: &str, mut parser: P) -> Result<Vec<u8>, io::Error>
    where
        P: PushEvent,
    {
        let mut output = Vec::new();
        let mut writer = AsyncJsonStreamWriter::new(&mut output);

        let feeder = SliceJsonFeeder::new(json_str.as_bytes());
        let mut json_parser = JsonParser::new(feeder);

        let mut last_push_return = Poll::Pending;
        while let Some(event) = json_parser.next_event().map_err(|e| json_parse_error(e))? {
            match event {
                actson::JsonEvent::NeedMoreInput => unreachable!(),
                _ => {
                    last_push_return = parser.push_event(event, &json_parser, &mut writer).await?;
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
        writer.finish_document().await?;
        assert_eq!(last_push_return, Poll::Ready(()));
        Ok(output)
    }
}
