use crate::proxy_config_file::{AuthMethod, RateLimitConfig};
use pingora_core::{
    protocols::{TcpKeepalive, ALPN},
    upstreams::peer::PeerOptions,
};
use std::{collections::BTreeMap, time::Duration};

/// The default rate limit for any endpoint.
pub const DEFAULT_RATE_LIMIT: isize = 5;

/// Health check frequency.
pub const DEFAULT_HEALTH_CHECK_FREQ: Option<Duration> = Some(Duration::from_secs(1));

/// Robin round parameter.
pub const ROBIN_ROUND_MAX_ITER: usize = 16;

/// Default peer options.
pub const DEFAULT_PEER_OPTIONS: PeerOptions = default_peer_options();

/// whether enable h2.
pub fn default_enable_h2() -> bool {
    true
}

/// whether enable h2.
pub fn default_h2c() -> bool {
    true
}

/// Default load balancing weight.
pub fn default_load_balancing_weight() -> usize {
    1
}

/// Default endpoint rate limit.
pub fn default_rate_limit() -> Option<RateLimitConfig> {
    Some(RateLimitConfig {
        limit: DEFAULT_RATE_LIMIT,
        duration: 1,
    })
}

/// By default, rate limit by seconds.
pub fn default_rate_limit_duration() -> u64 {
    1
}

/// Default endpoint body size limit: 512 bytes.
pub fn default_body_size_limit() -> Option<usize> {
    Some(512)
}

/// Default authentication method.
pub fn default_auth() -> Option<AuthMethod> {
    Some(AuthMethod::Bearer)
}

/// Default read timeout.
pub fn default_read_timeout() -> Option<u64> {
    Some(5)
}

/// Default write timeout.
pub fn default_write_timeout() -> Option<u64> {
    Some(5)
}

const DEFAULT_MAX_H2_STREAMS: usize = 128;
const DEFAULT_H2_KEEP_ALIVE_TIMEOUT: Option<Duration> = Some(Duration::from_secs(10));
const DEFAULT_H2_KEEP_ALIVE_INTERVAL: Option<Duration> = Some(Duration::from_secs(60));

/// Default upstream tcp stream PeerOptions.
const fn default_peer_options() -> PeerOptions {
    PeerOptions {
        bind_to: None,
        connection_timeout: Some(Duration::from_secs(10)),
        total_connection_timeout: Some(Duration::from_secs(30)),
        read_timeout: Some(Duration::from_secs(5)),
        idle_timeout: DEFAULT_H2_KEEP_ALIVE_TIMEOUT,
        write_timeout: Some(Duration::from_secs(5)),
        verify_cert: true,
        verify_hostname: true,
        alternative_cn: None,
        alpn: ALPN::H2,
        ca: None,
        tcp_keepalive: Some(TcpKeepalive {
            idle: Duration::from_secs(2 * 60 * 60), // 2 hours
            interval: Duration::from_secs(60),      // 1 minute
            count: 5,
        }),
        tcp_recv_buf: Some(65536),
        dscp: None,
        no_header_eos: false,
        h2_ping_interval: DEFAULT_H2_KEEP_ALIVE_INTERVAL,
        max_h2_streams: DEFAULT_MAX_H2_STREAMS,
        extra_proxy_headers: BTreeMap::new(),
        curves: None,
        second_keyshare: false,
        tcp_fast_open: false,
        tracer: None,
        custom_l4: None,
    }
}
