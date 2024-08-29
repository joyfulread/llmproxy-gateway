use clap::Parser;
use hyper::Uri;
use net_parse::{deserialize_uri, SocketAddr};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[clap(name = "basic", long_about = None)]
pub struct Opts {
    /// Path to the configuration file.
    #[clap(short, long)]
    pub config_file: PathBuf,
}

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct ExchangeOAuth {
    pub user: String,
    pub tenant_id: String,
    pub application_id: String,
    pub client_secret: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The binding address for auth-server.
    pub bind: SocketAddr,
    /// Outgoing server address, should contain both port
    #[serde(deserialize_with = "deserialize_uri")]
    pub outgoing_server: Uri,
    /// Credentials
    pub credentials: PathBuf,
    /// Runtime Workers
    #[serde(default = "default_workers")]
    pub workers: usize,
}

fn default_workers() -> usize {
    1
}
