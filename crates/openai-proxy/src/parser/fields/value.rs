//! Decode Generic Value type
use crate::parser::{io::json_parse_error, ParseEvent, PushEventNotify};
use actson::JsonEvent;
use json_stream_writer::AsyncJsonStreamWriter;
use std::task::Poll;
use tokio::io::AsyncWrite;

use super::utf8::Utf8StreamChecker;

#[derive(Debug)]
pub struct NullableValueState {
    stack: usize,
    done: bool,
    writing_string: Option<Utf8StreamChecker>,
    clear_buf: bool,
}

impl NullableValueState {
    pub fn new() -> Self {
        Self {
            stack: 0,
            done: false,
            writing_string: None,
            clear_buf: true,
        }
    }

    /// Specifically for messages parsing
    /// since the data is parsed twice, and
    /// we cannot clear the buffer on the first run.
    pub fn new_not_clean() -> Self {
        Self {
            stack: 0,
            done: false,
            writing_string: None,
            clear_buf: false,
        }
    }
}

impl NullableValueState {
    async fn init_writer<W: AsyncWrite + Send + Unpin>(
        &mut self,
        writer: &mut AsyncJsonStreamWriter<W>,
    ) -> Result<&mut Utf8StreamChecker, std::io::Error> {
        if self.writing_string.is_none() {
            if writer.expects_member_name() {
                writer.start_name_writer().await?;
            } else {
                writer.start_string_value_writer().await?;
            }
        }
        Ok(self
            .writing_string
            .get_or_insert_with(|| Utf8StreamChecker::new()))
    }
}

impl PushEventNotify for NullableValueState {
    type Ctx = ();

    async fn push_event<W: AsyncWrite + Send + Unpin, F: actson::feeder::JsonFeeder>(
        &mut self,
        event: ParseEvent,
        parser: &mut actson::JsonParser<F>,
        writer: &mut AsyncJsonStreamWriter<W>,
        _ctx: &mut Self::Ctx,
    ) -> Result<std::task::Poll<()>, std::io::Error> {
        // `fuse`
        if self.done {
            return Ok(Poll::Ready(()));
        }
        // JsonParser does all the validation.
        // Se we only need to keep track of the return stack to decide when the current object finishes.
        match event {
            ParseEvent::FillInput => {
                // optimization for writing string.
                let Some(buf) = parser.current_str_buffer() else {
                    return Ok(Poll::Pending);
                };
                if buf.is_empty() {
                    return Ok(Poll::Pending);
                }

                let decoder = self.init_writer(writer).await?;
                if !decoder.check_new_bytes(buf, false) {
                    return Err(json_parse_error("utf8 error"));
                }

                if writer.expects_member_name() {
                    writer.write_name_writer(buf).await?;
                } else {
                    writer.write_string_value_writer(buf).await?;
                }

                if self.clear_buf {
                    buf.clear();
                }
                return Ok(Poll::Pending);
            }
            ParseEvent::Json(JsonEvent::ValueString) => {
                let buf = parser.current_buffer();
                let decoder = self.init_writer(writer).await?;
                if !decoder.check_new_bytes(buf, false) {
                    return Err(json_parse_error("utf8 error"));
                }
                writer.write_string_value_writer(buf).await?;
                writer.finish_string_value_writer().await?;

                if self.clear_buf {
                    buf.clear();
                }
                self.writing_string = None;
            }
            ParseEvent::Json(JsonEvent::FieldName) => {
                let buf = parser.current_buffer();
                let decoder = self.init_writer(writer).await?;
                if !decoder.check_new_bytes(buf, false) {
                    return Err(json_parse_error("utf8 error"));
                }
                writer.write_name_writer(buf).await?;
                writer.finish_name_writer().await?;

                if self.clear_buf {
                    buf.clear();
                }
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
            self.done = true;
            Ok(Poll::Ready(()))
        } else {
            Ok(Poll::Pending)
        }
    }
}

#[cfg(test)]
mod test_value {
    use async_openai::types::{
        ChatCompletionToolChoiceOption, ChatCompletionToolType, FunctionName,
    };
    use serde::{Deserialize, Serialize};
    use serde_json::Value;

    use crate::parser::fields::{
        test_utils::{json_parse, test_json_parse},
        value::NullableValueState,
    };

    #[tokio::test]
    async fn test_parse_str() {
        let option = ChatCompletionToolChoiceOption::Named(
            async_openai::types::ChatCompletionNamedToolChoice {
                r#type: ChatCompletionToolType::Function,
                function: FunctionName {
                    name: "function-name".into(),
                },
            },
        );
        let parsed = test_json_parse(
            br#"{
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
            json_parse(br#"{}"#, NullableValueState::new())
                .await
                .unwrap(),
            b"{}"
        );
    }

    #[tokio::test]
    async fn test_parse_empty_arr() {
        assert_eq!(
            json_parse(br#"[]"#, NullableValueState::new())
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
        let output = json_parse(
            &serde_json::to_vec(&original).unwrap(),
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
            json_parse(b"null", NullableValueState::new())
                .await
                .unwrap(),
            b"null"
        );
    }

    #[tokio::test]
    async fn test_parse_invalid() {
        json_parse(
            br#"{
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
        json_parse(br#"{}{}"#, NullableValueState::new())
            .await
            .unwrap_err();
    }

    #[tokio::test]
    async fn test_parse_invalid3() {
        json_parse(
            br#"{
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

    #[tokio::test]
    async fn test_parser_suite_1() {
        let test_files = std::fs::read_dir("tests/parser_test_1").unwrap();
        let test_files = test_files.collect::<std::io::Result<Vec<_>>>().unwrap();
        for test_file in test_files.into_iter().filter_map(|e| {
            if e.file_type().is_ok_and(|n| n.is_file())
                && e.file_name().to_str().is_some_and(|n| !n.starts_with('.'))
            {
                Some(e.path())
            } else {
                None
            }
        }) {
            let file_content = tokio::fs::read(&test_file).await.unwrap();
            if test_file
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("fail")
            {
                assert!(json_parse(&file_content, NullableValueState::new())
                    .await
                    .is_err())
            } else {
                assert!(json_parse(&file_content, NullableValueState::new())
                    .await
                    .is_ok())
            }
        }
    }

    #[tokio::test]
    async fn test_parser_suite_2() {
        let test_files = std::fs::read_dir("tests/parser_test_2").unwrap();
        let test_files = test_files.collect::<std::io::Result<Vec<_>>>().unwrap();
        for test_file in test_files.into_iter().filter_map(|e| {
            if e.file_type().is_ok_and(|n| n.is_file())
                && e.file_name().to_str().is_some_and(|n| !n.starts_with('.'))
            {
                Some(e.path())
            } else {
                None
            }
        }) {
            let file_content = tokio::fs::read(&test_file).await.unwrap();
            if test_file
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("n_")
            {
                json_parse(&file_content, NullableValueState::new())
                    .await
                    .unwrap_err();
            } else {
                json_parse(&file_content, NullableValueState::new())
                    .await
                    .unwrap();
            }
        }
    }

    #[tokio::test]
    async fn test_parser_suite_3() {
        let file_content = tokio::fs::read("tests/sample.json").await.unwrap();
        let parsed = json_parse(&file_content, NullableValueState::new())
            .await
            .unwrap();

        let parsed_value = {
            let mut deserializer = serde_json::Deserializer::from_slice(&parsed);
            deserializer.disable_recursion_limit();
            let deserializer = serde_stacker::Deserializer::new(&mut deserializer);
            Value::deserialize(deserializer).unwrap()
        };

        carefully_drop_nested_arrays(parsed_value);

        fn carefully_drop_nested_arrays(value: Value) {
            let mut stack = vec![value];
            while let Some(value) = stack.pop() {
                if let Value::Array(array) = value {
                    stack.extend(array);
                }
            }
        }
    }

    #[tokio::test]
    async fn test_large_string() {
        let test_struct = Poem {
            poem: TEST_STRING.to_string(),
        };
        let test_struct_bytes = serde_json::to_vec(&test_struct).unwrap();
        let parsed: Poem = test_json_parse(&test_struct_bytes, NullableValueState::new())
            .await
            .unwrap();

        assert_eq!(test_struct, parsed);
    }

    #[tokio::test]
    async fn test_large_name_string() {
        let test_struct = serde_json::json!({
            TEST_STRING: TEST_STRING
        });
        let test_struct_bytes = serde_json::to_vec(&test_struct).unwrap();
        let parsed: Value = test_json_parse(&test_struct_bytes, NullableValueState::new())
            .await
            .unwrap();

        assert_eq!(test_struct, parsed);
    }

    #[derive(Deserialize, Serialize, PartialEq, Debug)]
    struct Poem {
        poem: String,
    }

    const TEST_STRING: &str = r##"
    花谢花飞花满天，红消香断有谁怜？
    游丝软系飘春榭，落絮轻沾扑绣帘。
    闺中女儿惜春暮，愁绪满怀无释处。
    手把花锄出绣帘，忍踏落花来复去。
    柳丝榆荚自芳菲，不管桃飘与李飞；
    桃李明年能再发，明年闺中知有谁？
    三月香巢已垒成，梁间燕子太无情！
    明年花发虽可啄，却不道人去梁空巢也倾。
    一年三百六十日，风刀霜剑严相逼；
    明媚鲜妍能几时，一朝漂泊难寻觅。
    花开易见落难寻，阶前愁杀葬花人，
    独倚花锄泪暗洒，洒上空枝见血痕。
    杜鹃无语正黄昏，荷锄归去掩重门；
    青灯照壁人初睡，冷雨敲窗被未温。
    怪奴底事倍伤神？半为怜春半恼春。
    怜春忽至恼忽去，至又无言去未闻。
    昨宵庭外悲歌发，知是花魂与鸟魂？
    花魂鸟魂总难留，鸟自无言花自羞；
    愿侬此日生双翼，随花飞到天尽头。
    天尽头，何处有香丘？
    未若锦囊收艳骨，一抔净土掩风流。
    质本洁来还洁去，强于污淖陷渠沟。
    尔今死去侬收葬，未卜侬身何日丧？
    侬今葬花人笑痴，他年葬侬知是谁？
    试看春残花渐落，便是红颜老死时；
    一朝春尽红颜老，花落人亡两不知！——程高通行本
    花谢花飞飞满天，红消香断有谁怜？
    游丝软系飘春榭，落絮轻沾扑绣帘。
    闺中女儿惜春暮，愁绪满怀无释处。
    手把花锄出绣帘，忍踏落花来复去？
    柳丝榆荚自芳菲，不管桃飘与李飞。
    桃李明年能再发，明年闺中知有谁？
    三月香巢已垒成，梁间燕子太无情！
    明年花发虽可啄，却不道人去梁空巢也倾。
    一年三百六十日，风刀霜剑严相逼。
    明媚鲜妍能几时？一朝漂泊难寻觅。
    花开易见落难寻，阶前闷死葬花人。
    独倚花锄泪暗洒，洒上空枝见血痕。
    杜鹃无语正黄昏，荷锄归去掩重门。
    青灯照壁人初睡，冷雨敲窗被未温。
    怪奴底事倍伤神？半为怜春半恼春。
    怜春忽至恼忽去，至又无言去不闻。
    昨宵庭外悲歌发，知是花魂与鸟魂。
    花魂鸟魂总难留，鸟自无言花自羞。
    愿奴胁下生双翼，随花飞到天尽头。
    天尽头，何处有香丘？
    未若锦囊收艳骨，一抷净土掩风流！
    质本洁来还洁去，强于污淖陷渠沟。
    尔今死去侬收葬，未卜侬身何日丧？
    侬今葬花人笑痴，他年葬侬知有谁？
    试看春残花渐落，便是红颜老死时。
    一朝春尽红颜老，花落人亡两不知！——甲戌本
    花谢花飞花满天，红消香断有谁怜？
    游丝软系飘春榭，落絮轻沾扑绣帘。
    帘中女儿惜春莫，愁绪满怀无处诉。
    手把花锄出绣帘，忍踏落花来复去？
    柳丝榆荚自芳菲，不管桃飘与柳飞。
    桃李明年能再发，明岁闺中知有谁？
    三月香巢已垒成，梁间燕子太无情！
    明年花发虽可啄，却不道人去梁空巢也倾。
    一年三百六十日，风刀霜剑严相逼。
    明媚鲜妍能几时？一朝漂泊难寻觅。
    花开易见落难寻，阶前闷杀葬花人。
    独把香锄泪暗洒，洒上花枝见血痕。
    杜鹃无语正黄昏，荷锄归去掩重门。
    青灯照壁人初睡，冷雨敲窗被未温。
    怪奴底事倍伤神？半为怜春半恼春。
    怜春忽至恼忽去，至又无言去不闻。
    昨宵庭外悲歌发，知是花魂与鸟魂。
    花魂鸟魂总难留，鸟自无言花自羞。
    愿奴胁下生双翼，随花飞落天尽头。
    天尽头，何处有香丘？
    未若锦囊收艳骨，一抔冷土掩风流。
    质本洁来还洁去，强于污淖陷渠沟。
    尔今死去奴收葬，未卜奴身何日亡？
    奴今葬花人笑痴，他年葬奴知是谁？
    试看春残花渐落，便是红颜老死时！
    一朝春尽红颜老，花落人亡两不知。——周汝昌校本
    "##;
}
