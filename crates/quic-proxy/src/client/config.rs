use std::{net::SocketAddr, time::Duration};

use net_parse::Host;

use crate::defaults::*;

#[derive(Clone)]
pub struct ProxyClientConfig {
    /// How to proxy.
    pub proxy_config: ProxyConfig,
    /// Connection parameters.
    pub connection_config: ConnectionConfig,
}

#[derive(Clone)]
pub struct ProxyConfig {
    pub proxy_server_addr: SocketAddr,
    pub proxy_server_name: Host,
    pub target_host: Host,
    pub target_port: u16,
}

#[derive(Clone)]
pub struct ConnectionConfig {
    /// timeout for receiving and resolving proxy host name.
    pub quic_connect_timeout: Duration,
    /// timeout for making a new tcp connection to target server.
    pub tcp_connect_timeout: Duration,
    /// h2 config.
    pub h2_config: H2Config,
    /// frequently check connection state and reconnect on failure.
    pub health_check_gap: Duration,
}

#[derive(Clone)]
pub struct H2Config {
    pub h2_keep_alive_while_idle: bool,
    pub h2_keep_alive_interval: Option<Duration>,
    pub h2_keep_alive_timeout: Duration,
    pub h2_adaptive_window: bool,
    pub h2_initial_connection_window_size: Option<u32>,
    pub h2_initial_stream_window_size: Option<u32>,
    pub h2_max_frame_size: Option<u32>,
}

impl Default for ConnectionConfig {
    fn default() -> Self {
        Self {
            quic_connect_timeout: DEFAULT_QUIC_CONNECT_TIMEOUT,
            tcp_connect_timeout: DEFAULT_TCP_CONNECT_TIMEOUT,
            h2_config: Default::default(),
            health_check_gap: DEFAULT_HEALTH_CHECK_GAP,
        }
    }
}

impl Default for H2Config {
    fn default() -> Self {
        Self {
            h2_keep_alive_while_idle: true,
            h2_keep_alive_interval: DEFAULT_H2_KEEP_ALIVE_INTERVAL,
            h2_keep_alive_timeout: DEFAULT_H2_KEEP_ALIVE_TIMEOUT,
            h2_adaptive_window: true,
            h2_initial_connection_window_size: Some(DEFAULT_H2_INIT_CONNECTION_WINDOW),
            h2_initial_stream_window_size: Some(DEFAULT_H2_INIT_STREAM_WINDOW),
            h2_max_frame_size: Some(DEFAULT_H2_MAX_FRAME_SIZE),
        }
    }
}
