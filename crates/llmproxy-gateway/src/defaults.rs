use pingora_core::{
    protocols::{TcpKeepalive, ALPN},
    upstreams::peer::PeerOptions,
};
use std::time::Duration;

/// The default rate limit for any endpoint.
pub const DEFAULT_RATE_LIMIT: Option<isize> = Some(5);

/// Host name for health check.
pub const HEALTHCHECK_HOST: &str = "gateway";

/// Health check frequency.
pub const DEFAULT_HEALTH_CHECK_FREQ: Option<Duration> = Some(Duration::from_secs(1));

/// Robin round parameter.
pub const ROBIN_ROUND_MAX_ITER: usize = 64;

/// Default upstream tcp stream PeerOptions.
pub fn peer_options() -> PeerOptions {
    let mut peer_options = PeerOptions::new();
    peer_options.alpn = ALPN::H2H1;
    peer_options.tcp_keepalive = Some(TcpKeepalive {
        idle: Duration::from_secs(2 * 60 * 60), // 2 hours
        interval: Duration::from_secs(60),      // 1 minute
        count: 5,
    });
    peer_options.max_h2_streams = 20;
    peer_options
}
