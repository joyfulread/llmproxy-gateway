use clap::Parser;
use net_parse::SocketAddr;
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
    /// downstream db query
    pub db_query_addr: SocketAddr,
    /// api key secret key
    pub api_key_secret: PathBuf,
    /// delete api key cooldown
    pub delete_apikey_cooldown: PathBuf,
    /// workers
    #[serde(default = "default_workers")]
    pub workers: usize,
}

fn default_workers() -> usize {
    available_parallelism().unwrap().into()
}
