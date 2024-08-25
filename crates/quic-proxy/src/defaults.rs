use quinn::{TransportConfig, VarInt};
use std::{
    sync::{Arc, LazyLock},
    time::Duration,
};

pub const DEFAULT_H2_KEEP_ALIVE_TIMEOUT: Duration = Duration::from_secs(30);
pub const DEFAULT_H2_KEEP_ALIVE_INTERVAL: Option<Duration> = Some(Duration::from_secs(60));
pub const DEFAULT_GRACEFUL_SHUTDOWN: Option<Duration> = Some(Duration::from_secs(30));
pub const DEFAULT_QUIC_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
pub const DEFAULT_TCP_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
pub const DEFAULT_HEALTH_CHECK_GAP: Duration = Duration::from_secs(1);
pub const DEFAULT_PING_TIMEOUT: u64 = 1;
const DEFAULT_MAX_BIDI: VarInt = VarInt::from_u32(4096);
const DEFAULT_MAX_UNI: VarInt = VarInt::from_u32(0);
const DEFAULT_MAX_IDLE_TIMEOUT: VarInt = VarInt::from_u32(60 * 1000);
const DEFAULT_KEEP_ALIVE: Option<Duration> = Some(Duration::from_secs(20));

pub static DEFAULT_TRANSPORT_CONFIG: LazyLock<Arc<TransportConfig>> = LazyLock::new(|| {
    let mut transport = TransportConfig::default();
    transport.max_concurrent_bidi_streams(DEFAULT_MAX_BIDI);
    transport.max_concurrent_uni_streams(DEFAULT_MAX_UNI);
    transport.max_idle_timeout(Some(DEFAULT_MAX_IDLE_TIMEOUT.into()));
    transport.keep_alive_interval(DEFAULT_KEEP_ALIVE);
    Arc::new(transport)
});
