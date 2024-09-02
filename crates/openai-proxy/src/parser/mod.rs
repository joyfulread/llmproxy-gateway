use std::task::Poll;

use actson::{feeder::JsonFeeder, JsonEvent, JsonParser};
use struson::writer::async_stream_writer::AsyncJsonStreamWriter;
use tokio::io::AsyncWrite;

pub mod chat_completion;
pub mod fields;
pub mod io;
pub mod macros;

pub trait PushEvent {
    /// If ready is returned, return to json upper layer.
    async fn push_event<W: AsyncWrite + Unpin + Send, F: JsonFeeder>(
        &mut self,
        event: JsonEvent,
        parser: &JsonParser<F>,
        writer: &mut AsyncJsonStreamWriter<W>,
    ) -> Result<Poll<()>, std::io::Error>;
}
