use crate::{
    expect_event,
    parser::{io::json_parse_error, PushEvent},
};
use actson::JsonEvent;
use std::task::Poll;
use struson::writer::{async_stream_writer::AsyncJsonStreamWriter, JsonStreamWriter};
use tokio::io::AsyncWrite;

use super::value::NullableValueState;

// /// [`openai::types::CreateChatCompletionRequest::messages`]
// pub struct MessagesState {
//     count: usize,
//     state: MessagesStateInner,
// }

// pub enum MessagesStateInner {
//     Init,
//     InArray, // min: 1
//     InMessage {
//         to_remote: NullableValueState,
//         to_analyze: NullableValueState,
//     },
// }

// impl PushEvent for MessagesState {
//     async fn push_event<W: AsyncWrite + Send + Unpin, F: actson::feeder::JsonFeeder>(
//         &mut self,
//         event: JsonEvent,
//         parser: &actson::JsonParser<F>,
//         writer: &mut AsyncJsonStreamWriter<W>,
//     ) -> Result<Poll<()>, std::io::Error> {
//         match &mut self.state {
//             MessagesState::Init => {
//                 expect_event!(event, JsonEvent::StartArray);
//                 writer.begin_array()?;
//                 *self = MessagesState::InArray;
//                 Ok(Poll::Pending)
//             }
//             MessagesState::InArray => match event {
//                 JsonEvent::EndArray => {
//                     if *len == 0 {
//                         Err(json_parse_error("must contain at least one message"))
//                     } else {
//                         Ok(Poll::Ready(()))
//                     }
//                 }
//                 JsonEvent::StartObject => {
//                     let mut storage = Vec::new();
//                     let storage_writer = JsonStreamWriter::new(&mut storage);
//                     Ok(Poll::Ready(()))
//                 }
//                 _ => Err(json_parse_error("expecting object in messages")),
//             },
//             MessagesState::InMessage {
//                 to_remote,
//                 to_analyze,
//             } => {
//                 if let Poll::Ready(()) = to_remote.push_event(event, parser, writer)? {
//                     *self = MessagesState::InArray
//                 }
//             }
//         }
//     }
// }

// // pub enum ChatCompletionRequestMessage {
// //     System(ChatCompletionRequestSystemMessage),
// //     User(ChatCompletionRequestUserMessage),
// //     Assistant(ChatCompletionRequestAssistantMessage),
// //     Tool(ChatCompletionRequestToolMessage),
// //     Function(ChatCompletionRequestFunctionMessage),
// // }

// pub enum RequestMessageState {}
