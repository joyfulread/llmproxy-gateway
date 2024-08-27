use clap::Parser;
use hyper::Uri;
use net_parse::{deserialize_uri, Host, SocketAddr};
use serde::Deserialize;
use std::path::PathBuf;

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
    /// Path to the access private key.
    pub access_private_key: PathBuf,
    /// Path to the refresh private key.
    pub refresh_private_key: PathBuf,
    /// The domain of this server, for cookies.
    pub auth_server_domain: Host,
    /// Upstream api for checking credentials (addr).
    pub credentials_api_addr: SocketAddr,
    /// Upstream api for checking credentials (path).
    #[serde(deserialize_with = "deserialize_uri")]
    pub credentials_api_path: Uri,
    /// redis for k-v store.
    pub redis: String,
    /// The duration in seconds for which an access token is valid.
    #[serde(default = "default_access_token_valid_for_secs")]
    pub access_token_valid_for_secs: u64,
    /// The duration in seconds for which a refresh token is valid.
    #[serde(default = "default_refresh_token_valid_for_secs")]
    pub refresh_token_valid_for_secs: u64,
    /// Max number of refresh tokens per user id.
    #[serde(default = "default_max_refresh_token_per_user")]
    pub max_refresh_token_per_user: u32,
    #[serde(default = "default_workers")]
    pub workers: usize,
}

fn default_access_token_valid_for_secs() -> u64 {
    15 * 60
}

fn default_refresh_token_valid_for_secs() -> u64 {
    30 * 24 * 60 * 60
}

fn default_max_refresh_token_per_user() -> u32 {
    8
}

fn default_workers() -> usize {
    2
}
