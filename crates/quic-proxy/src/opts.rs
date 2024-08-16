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
}

fn default_workers() -> usize {
    available_parallelism().unwrap().into()
}

const DEFAULT_GRACEFUL_SHUTDOWN: Option<Duration> = Some(Duration::from_secs(15));
const DEFAULT_QUIC_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const DEFAULT_TCP_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

const fn default_grace_period() -> Option<Duration> {
    DEFAULT_GRACEFUL_SHUTDOWN
}
const fn default_quic_connect_timeout() -> Duration {
    DEFAULT_QUIC_CONNECT_TIMEOUT
}
const fn default_tcp_connect_timeout() -> Duration {
    DEFAULT_TCP_CONNECT_TIMEOUT
}
