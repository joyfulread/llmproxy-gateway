pub mod error;
pub mod proxy_client;
pub mod proxy_server;
pub mod quic;

pub const SUCCESS: i32 = 0;
pub const PING: u8 = 0;
pub const HOST_NAME_MAX: usize = 253;
