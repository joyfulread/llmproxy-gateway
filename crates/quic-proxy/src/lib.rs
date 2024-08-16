pub mod client;
pub mod defaults;
pub mod error;
pub mod quic;
pub mod server;

pub const SUCCESS: i32 = 0;
pub const PING: u8 = 0;
pub const HOST_NAME_MAX: usize = 253;
