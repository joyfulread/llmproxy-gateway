//! Note that this file is basically a static config file.
//! Modify this to adapt to the network conditions.
use quinn::{congestion, AckFrequencyConfig, TransportConfig, VarInt};
use std::{
    sync::{Arc, LazyLock},
    time::Duration,
};

use crate::server::opts::NsResolveOptions;

pub const DEFAULT_H2_KEEP_ALIVE_TIMEOUT: Duration = Duration::from_secs(30);
pub const DEFAULT_H2_KEEP_ALIVE_INTERVAL: Option<Duration> = Some(Duration::from_secs(60));
pub const DEFAULT_H2_INIT_CONNECTION_WINDOW: u32 = STREAM_RECEIVE_WINDOW.into_inner() as u32;
pub const DEFAULT_H2_INIT_STREAM_WINDOW: u32 = STREAM_RECEIVE_WINDOW.into_inner() as u32;
pub const DEFAULT_H2_MAX_FRAME_SIZE: u32 = 64 * 1024;
pub const DEFAULT_GRACEFUL_SHUTDOWN: Option<Duration> = Some(Duration::from_secs(30));
pub const DEFAULT_QUIC_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
pub const DEFAULT_TCP_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
pub const DEFAULT_HEALTH_CHECK_GAP: Duration = Duration::from_secs(1);
pub const DEFAULT_PING_TIMEOUT: u64 = 1;
pub const DEFAULT_NS_RESOLVE_OPTIONS: NsResolveOptions = NsResolveOptions {
    // 1 hour per refresh
    ns_refresh_duration: Duration::from_secs(3600),
    // 5 seconds
    ns_resolve_retry_gap: Duration::from_secs(5),
    // max 5 minutes
    ns_resolve_max_retry: 60,
};

const DEFAULT_MAX_BIDI: VarInt = VarInt::from_u32(1024);
const DEFAULT_MAX_UNI: VarInt = VarInt::from_u32(0);
const DEFAULT_MAX_IDLE_TIMEOUT: VarInt = VarInt::from_u32(2000); // 2s
const DEFAULT_KEEP_ALIVE: Duration = Duration::from_millis(500); // 0.5s
const DEFAULT_INIT_RTT: Duration = Duration::from_millis(200); // rtt 200ms
const RECEIVE_WINDOW: VarInt = VarInt::from_u32(100 * 1024 * 1024 / 8 * 200 / 1000); // 100Mbits * 200ms
const STREAM_RECEIVE_WINDOW: VarInt = VarInt::from_u32(20 * 1024 * 1024 / 8 * 200 / 1000); // 20Mbits * 200ms

pub static DEFAULT_TRANSPORT_CONFIG: LazyLock<Arc<TransportConfig>> = LazyLock::new(|| {
    let mut transport = TransportConfig::default();
    transport.max_concurrent_bidi_streams(DEFAULT_MAX_BIDI);
    transport.max_concurrent_uni_streams(DEFAULT_MAX_UNI);
    transport.max_idle_timeout(Some(DEFAULT_MAX_IDLE_TIMEOUT.into()));
    transport.keep_alive_interval(Some(DEFAULT_KEEP_ALIVE));
    transport.ack_frequency_config(Some(AckFrequencyConfig::default()));
    transport.initial_rtt(DEFAULT_INIT_RTT);
    transport.receive_window(RECEIVE_WINDOW);
    transport.stream_receive_window(STREAM_RECEIVE_WINDOW);
    transport.send_window(STREAM_RECEIVE_WINDOW.into_inner());
    transport.congestion_controller_factory(Arc::new(congestion::BbrConfig::default()));
    Arc::new(transport)
});
