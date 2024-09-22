use clap::Parser;
use net_parse::{Host, SocketAddr};
use serde::Deserialize;
use std::{path::PathBuf, thread::available_parallelism};

#[derive(Parser, Debug)]
#[clap(name = "basic", long_about = None)]
pub struct Opts {
    /// Path to the configuration file.
    #[clap(short, long)]
    pub config_file: PathBuf,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The binding address for auth-server.
    pub bind: SocketAddr,
    /// QUIC client tls auth.
    pub key: PathBuf,
    pub cert: PathBuf,
    /// openai proxy settings.
    pub proxy_server_addr: std::net::SocketAddr,
    pub proxy_server_name: Host,
    pub target_host: Host,
    pub target_port: u16,
    /// downstream db query
    pub db_query_addr: SocketAddr,
    /// downstream manager
    pub key_manager: SocketAddr,
    /// rate limit policy.
    pub rate_limit_policy: PathBuf,
    /// pricing policy.
    pub pricing_policy: PathBuf,
    /// concurrency policy.
    pub concurrency_policy: PathBuf,
    /// redis for k-v store.
    pub redis: String,
    /// api key secret.
    pub api_key_secret: PathBuf,
    /// runtime.
    #[serde(default = "default_workers")]
    pub workers: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProxyInfo {}

fn default_workers() -> usize {
    available_parallelism().unwrap().into()
}
