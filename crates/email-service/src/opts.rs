use clap::Parser;
use hyper::Uri;
use lettre::transport::smtp::authentication::Credentials;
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The binding address for auth-server.
    pub bind: SocketAddr,
    /// Outgoing server address, should contain both port
    #[serde(deserialize_with = "deserialize_uri")]
    pub outgoing_server: Uri,
    /// Credentials
    pub credentials: Credentials,
}
