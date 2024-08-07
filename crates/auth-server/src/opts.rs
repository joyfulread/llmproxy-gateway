use clap::Parser;
use reqwest::Url;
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
    pub bind: gateway::SocketAddrConfig,
    /// Path to the access private key.
    pub access_private_key: PathBuf,
    /// Path to the refresh private key.
    pub refresh_private_key: PathBuf,
    /// The domain of this server, for cookies.
    pub auth_server_domain: Url,
    /// Upstream api for checking credentials.
    pub credentials_api: Url,
    /// redis for k-v store.
    pub redis: Url,
    /// The duration in seconds for which an access token is valid.
    #[serde(default = "default_access_token_valid_for_secs")]
    pub access_token_valid_for_secs: u64,
    /// The duration in seconds for which a refresh token is valid.
    #[serde(default = "default_refresh_token_valid_for_secs")]
    pub refresh_token_valid_for_secs: u64,
    #[serde(default = "default_workers")]
    pub workers: usize,
}

fn default_access_token_valid_for_secs() -> u64 {
    15 * 60
}

fn default_refresh_token_valid_for_secs() -> u64 {
    30 * 24 * 60 * 60
}

fn default_workers() -> usize {
    2
}
