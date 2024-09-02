use std::task::Poll;

use actson::{feeder::JsonFeeder, JsonEvent, JsonParser};
use struson::writer::async_stream_writer::AsyncJsonStreamWriter;
use tokio::io::AsyncWrite;

pub mod chat_completion;
pub mod fields;
pub mod io;
pub mod macros;

pub enum ParseEvent {
    /// Sent after parser has been pushed new buffer.
    FillInput,
    Json(JsonEvent),
}

pub trait PushEventNotify {
    /// If ready is returned, return to json upper layer.
    async fn push_event<W: AsyncWrite + Unpin + Send, F: JsonFeeder>(
        &mut self,
        event: ParseEvent,
        parser: &JsonParser<F>,
        writer: &mut AsyncJsonStreamWriter<W>,
    ) -> Result<Poll<()>, std::io::Error>;
}

pub trait PushEvent {
    /// If ready is returned, return to json upper layer.
    async fn push_event<W: AsyncWrite + Unpin + Send, F: JsonFeeder>(
        &mut self,
        event: JsonEvent,
        parser: &JsonParser<F>,
        writer: &mut AsyncJsonStreamWriter<W>,
    ) -> Result<Poll<()>, std::io::Error>;
}

/// `{"poem": "some very large string"}`
#[cfg(test)]
mod test_parse_large_string {
    use std::task::Poll;

    use actson::{feeder::JsonFeeder, tokio::AsyncBufReaderJsonFeeder, JsonEvent, JsonParser};
    use serde::{Deserialize, Serialize};
    use struson::writer::async_stream_writer::AsyncJsonStreamWriter;
    use tokio::io::{AsyncWrite, BufReader};

    use crate::{expect_event, ignore_fill_input};

    use super::{io::json_parse_error, ParseEvent, PushEventNotify};

    #[tokio::test]
    async fn test_large_string() {
        let poem = Poem {
            poem: TEST_STRING.to_string(),
        };
        let json_str = serde_json::to_string(&poem).unwrap();
        let feeder =
            AsyncBufReaderJsonFeeder::new(BufReader::with_capacity(128, json_str.as_bytes()));
        let mut parser = JsonParser::new(feeder);
        let mut output = Vec::new();
        let mut writer = AsyncJsonStreamWriter::new(&mut output);
        let mut state = PoemState::Init;

        while let Some(event) = parser.next_event().unwrap() {
            match event {
                JsonEvent::NeedMoreInput => {
                    parser.feeder.fill_buf().await.unwrap();
                    if state
                        .push_event(ParseEvent::FillInput, &parser, &mut writer)
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
                event => {
                    if state
                        .push_event(ParseEvent::Json(event), &parser, &mut writer)
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
            }
        }

        writer.finish_document().await.unwrap();

        assert_eq!(poem, serde_json::from_slice(&output).unwrap())
    }

    enum PoemState {
        Init,
        Field,
        // started, pos
        Value(bool, usize),
    }

    impl PushEventNotify for PoemState {
        async fn push_event<W: AsyncWrite + Unpin + Send, F: JsonFeeder>(
            &mut self,
            event: ParseEvent,
            parser: &JsonParser<F>,
            writer: &mut AsyncJsonStreamWriter<W>,
        ) -> Result<std::task::Poll<()>, std::io::Error> {
            match self {
                PoemState::Init => {
                    let event = ignore_fill_input!(event);
                    expect_event!(event, JsonEvent::StartObject);
                    *self = PoemState::Field;
                    writer.begin_object().await?;
                    Ok(Poll::Pending)
                }
                PoemState::Field => {
                    let event = ignore_fill_input!(event);
                    expect_event!(event, JsonEvent::FieldName);
                    let name = parser.current_str().map_err(json_parse_error)?;
                    writer.name(name).await?;
                    *self = PoemState::Value(false, 0);
                    Ok(Poll::Pending)
                }
                PoemState::Value(started, received) => match event {
                    ParseEvent::FillInput => {
                        let Some(buf) = parser.current_str_buffer() else {
                            return Ok(Poll::Pending);
                        };
                        if buf.len() > *received {
                            if !*started {
                                writer.start_string_value_writer().await?;
                                *started = true;
                            }
                            writer.write_string_value_writer(&buf[*received..]).await?;
                            *received = buf.len();
                        }
                        Ok(Poll::Pending)
                    }
                    ParseEvent::Json(event) => match event {
                        JsonEvent::ValueString => {
                            let buf = parser.current_str().unwrap().as_bytes();
                            if !*started {
                                writer.start_string_value_writer().await?;
                                *started = true;
                            }
                            if buf.len() > *received {
                                writer.write_string_value_writer(&buf[*received..]).await?;
                                *received = buf.len();
                            }
                            writer.finish_string_value_writer().await?;
                            Ok(Poll::Pending)
                        }
                        JsonEvent::EndObject => {
                            // it maybe safer to finish string value writer here,
                            // in case of bad string value writer causing problem.
                            writer.end_object().await?;
                            Ok(Poll::Ready(()))
                        }
                        _ => panic!("wrong event"),
                    },
                },
            }
        }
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
