use crate::defaults::*;
use clap::Parser;
use net_parse::Host;
use serde::Deserialize;
use std::{
    net::SocketAddr, path::PathBuf, sync::LazyLock, thread::available_parallelism, time::Duration,
};

pub static CONF: LazyLock<ProxyServerConfig> = LazyLock::new(|| {
    let opts = Opts::parse();
    let conf_file = std::fs::read(opts.config_file).unwrap();
    serde_yml::from_slice(&conf_file).unwrap()
});

#[derive(Parser, Debug)]
#[clap(name = "basic", long_about = None)]
struct Opts {
    /// Path to the configuration file.
    #[clap(short, long)]
    pub config_file: PathBuf,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProxyServerConfig {
    /// server binding
    pub bind: SocketAddr,
    /// client sni
    pub client_sni: Host,
    /// server tls key
    pub key: PathBuf,
    /// server tls cert
    pub cert: PathBuf,
    /// runtime worker threads
    #[serde(default = "default_workers")]
    pub workers: usize,
    /// grace period before server shutdown
    #[serde(default = "default_grace_period")]
    pub grace_period: Option<Duration>,
    /// timeout for establishing QUIC connection
    #[serde(default = "default_quic_connect_timeout")]
    pub quic_connect_timeout: Duration,
    /// timeout for establishing TCP connection
    #[serde(default = "default_tcp_connect_timeout")]
    pub tcp_connect_timeout: Duration,
    /// dns resolve configs
    #[serde(default = "default_ns_resolve_config")]
    pub ns_resolve_config: NsResolveOptions,
}

/// Dns Resolve Options
#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NsResolveOptions {
    pub ns_refresh_duration: Duration,
    pub ns_resolve_retry_gap: Duration,
    pub ns_resolve_max_retry: u8,
}

fn default_workers() -> usize {
    available_parallelism().unwrap().into()
}

const fn default_grace_period() -> Option<Duration> {
    DEFAULT_GRACEFUL_SHUTDOWN
}
const fn default_quic_connect_timeout() -> Duration {
    DEFAULT_QUIC_CONNECT_TIMEOUT
}
const fn default_tcp_connect_timeout() -> Duration {
    DEFAULT_TCP_CONNECT_TIMEOUT
}
const fn default_ns_resolve_config() -> NsResolveOptions {
    const {
        NsResolveOptions {
            // 1 hour per refresh
            ns_refresh_duration: Duration::from_secs(3600),
            // 5 seconds
            ns_resolve_retry_gap: Duration::from_secs(5),
            // max 5 minutes
            ns_resolve_max_retry: 60,
        }
    }
}
