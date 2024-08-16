use std::time::Duration;

pub const DEFAULT_H2_KEEP_ALIVE_TIMEOUT: Duration = Duration::from_secs(60);
pub const DEFAULT_GRACEFUL_SHUTDOWN: Option<Duration> = Some(Duration::from_secs(30));
pub const DEFAULT_QUIC_CONNECT_TIMEOUT: Duration = Duration::from_secs(1);
pub const DEFAULT_TCP_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
