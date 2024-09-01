use std::{io::Write, task::Poll};

use actson::{feeder::JsonFeeder, JsonEvent, JsonParser};
use struson::writer::JsonStreamWriter;

pub mod chat_completion;
pub mod fields;
pub mod io;
pub mod macros;

pub trait PushEvent {
    /// If ready is returned, return to json upper layer.
    fn push_event<W: Write, F: JsonFeeder>(
        &mut self,
        event: JsonEvent,
        parser: &JsonParser<F>,
        writer: &mut JsonStreamWriter<W>,
    ) -> Result<Poll<()>, std::io::Error>;
}
