use clap::Parser;
use hyper::Uri;
use net_parse::{deserialize_uri_option, Host, SocketAddr};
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
    // QUIC client tls auth.
    pub key: PathBuf,
    pub cert: PathBuf,
    // openai proxy settings.
    pub proxy_server_addr: std::net::SocketAddr,
    pub proxy_server_name: Host,
    pub target_host: Host,
    pub target_port: u16,
    // openai settings
    #[serde(default)]
    #[serde(deserialize_with = "deserialize_uri_option")]
    pub openai_base: Option<Uri>,
    pub api_key_file: PathBuf,
    // upstream
    pub upstream_addr: SocketAddr,
    // runtime.
    #[serde(default = "default_workers")]
    pub workers: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProxyInfo {}

fn default_workers() -> usize {
    available_parallelism().unwrap().into()
}
