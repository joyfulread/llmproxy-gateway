use clap::Parser;
use hyper::Uri;
use net_parse::{deserialize_uri, SocketAddr};
use serde::Deserialize;
use std::path::PathBuf;
use url::Url;

use crate::is_valid::PasswordConfig;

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
    /// Password requirement
    pub config: PasswordConfig,
    /// downstream db query
    pub db_query_addr: SocketAddr,
    #[serde(deserialize_with = "deserialize_uri")]
    pub db_query_email_password: Uri,
    /// auth sign in url (redirected to)
    pub auth_signin: Url,
    /// sign in private key
    pub signin_private_key: PathBuf,
    /// sign in challenge valid for seconds
    #[serde(default = "default_signin_challenge_valid_for")]
    pub signin_challenge_valid_for: u64,
    /// redis for k-v store.
    #[serde(deserialize_with = "deserialize_uri")]
    pub redis: Uri,
    /// number of workers
    #[serde(default = "default_workers")]
    pub workers: usize,
}

fn default_signin_challenge_valid_for() -> u64 {
    10
}

fn default_workers() -> usize {
    2
}
