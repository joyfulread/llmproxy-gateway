use std::task::Poll;

use actson::{feeder::JsonFeeder, JsonEvent, JsonParser};
use json_stream_writer::AsyncJsonStreamWriter;
use tokio::io::AsyncWrite;

pub mod chat_completion;
pub mod fields;
pub mod io;
pub mod macros;
mod test;

#[derive(Clone, Copy, Debug)]
pub enum ParseEvent {
    /// Sent after parser has been pushed new buffer.
    FillInput,
    Json(JsonEvent),
}

pub trait PushEventNotify {
    type Ctx;

    /// If ready is returned, return to json upper layer.
    async fn push_event<W: AsyncWrite + Unpin + Send, F: JsonFeeder>(
        &mut self,
        event: ParseEvent,
        parser: &JsonParser<F>,
        writer: &mut AsyncJsonStreamWriter<W>,
        cx: &mut Self::Ctx,
    ) -> Result<Poll<()>, std::io::Error>;
}
