use crate::proxy_config_file::AuthMethod;
use pingora_core::{
    protocols::{TcpKeepalive, ALPN},
    upstreams::peer::PeerOptions,
};
use std::time::Duration;

/// The default rate limit for any endpoint.
pub const DEFAULT_RATE_LIMIT: Option<isize> = Some(5);

/// Health check frequency.
pub const DEFAULT_HEALTH_CHECK_FREQ: Option<Duration> = Some(Duration::from_secs(1));

/// Robin round parameter.
pub const ROBIN_ROUND_MAX_ITER: usize = 16;

/// whether enable h2.
pub fn default_enable_h2() -> bool {
    true
}

/// whether enable h2.
pub fn default_h2c() -> bool {
    true
}

/// Default load balancing weight.
pub fn default_load_balancing_weight() -> Option<usize> {
    Some(1)
}

/// Default endpoint rate limit.
pub fn default_rate_limit() -> Option<isize> {
    DEFAULT_RATE_LIMIT
}

/// Default authentication method.
pub fn default_auth() -> Option<AuthMethod> {
    Some(AuthMethod::Bearer)
}

const DEFAULT_MAX_H2_STREAMS: usize = 128;
const DEFAULT_H2_KEEP_ALIVE_TIMEOUT: Option<Duration> = Some(Duration::from_secs(10 * 60));
const DEFAULT_H2_KEEP_ALIVE_INTERVAL: Option<Duration> = Some(Duration::from_secs(60));

/// Default upstream tcp stream PeerOptions.
pub fn default_peer_options() -> PeerOptions {
    let mut peer_options = PeerOptions::new();
    peer_options.alpn = ALPN::H2; // all h2 backends.
    peer_options.connection_timeout = Some(Duration::from_secs(10));
    peer_options.total_connection_timeout = Some(Duration::from_secs(30));
    peer_options.read_timeout = Some(Duration::from_secs(5));
    peer_options.write_timeout = Some(Duration::from_secs(5));
    peer_options.verify_cert = true;
    peer_options.verify_hostname = true;
    peer_options.h2_ping_interval = DEFAULT_H2_KEEP_ALIVE_INTERVAL;
    peer_options.max_h2_streams = DEFAULT_MAX_H2_STREAMS;
    peer_options.idle_timeout = DEFAULT_H2_KEEP_ALIVE_TIMEOUT;
    peer_options.second_keyshare = true;
    peer_options.tcp_recv_buf = Some(65536);
    peer_options.tcp_keepalive = Some(TcpKeepalive {
        idle: Duration::from_secs(2 * 60 * 60), // 2 hours
        interval: Duration::from_secs(60),      // 1 minute
        count: 5,
    });
    peer_options
}
