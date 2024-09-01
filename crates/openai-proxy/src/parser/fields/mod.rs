pub mod function_call;
pub mod stop;
pub mod stream_options;
pub mod tool_choice;
pub mod value;

#[cfg(test)]
pub mod test_utils {
    use std::{fmt::Debug, io};

    use crate::parser::{io::json_parse_error, PushEvent};
    use actson::{feeder::SliceJsonFeeder, JsonParser};
    use serde::{de::DeserializeOwned, Serialize};
    use struson::writer::{JsonStreamWriter, JsonWriter};

    pub fn test_json_parse_impl<T, P>(data: &T, mut parser: P) -> Result<T, io::Error>
    where
        T: Serialize + DeserializeOwned + Debug,
        P: PushEvent,
    {
        let json_str = serde_json::to_string(data).unwrap();

        let mut output = Vec::new();
        let mut writer = JsonStreamWriter::new(&mut output);

        let feeder = SliceJsonFeeder::new(json_str.as_bytes());
        let mut json_parser = JsonParser::new(feeder);

        while let Some(event) = json_parser.next_event().map_err(|e| json_parse_error(e))? {
            match event {
                actson::JsonEvent::NeedMoreInput => unreachable!(),
                _ => {
                    let _ = parser.push_event(event, &json_parser, &mut writer)?;
                }
            }
        }
        writer.finish_document()?;

        let decoded: T = serde_json::from_slice(&output).unwrap();
        Ok(decoded)
    }

    pub fn test_json_str_parse<T, P>(json_str: &str, mut parser: P) -> Result<T, io::Error>
    where
        T: DeserializeOwned + Debug,
        P: PushEvent,
    {
        let mut output = Vec::new();
        let mut writer = JsonStreamWriter::new(&mut output);

        let feeder = SliceJsonFeeder::new(json_str.as_bytes());
        let mut json_parser = JsonParser::new(feeder);

        while let Some(event) = json_parser.next_event().map_err(|e| json_parse_error(e))? {
            match event {
                actson::JsonEvent::NeedMoreInput => unreachable!(),
                _ => {
                    let _ = parser.push_event(event, &json_parser, &mut writer)?;
                }
            }
        }
        writer.finish_document()?;

        let decoded: T = serde_json::from_slice(&output).unwrap();
        Ok(decoded)
    }
}
