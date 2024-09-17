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
    /// redis for k-v store.
    pub redis: String,
    /// log sqlx
    #[serde(default = "default_sqlx_logging")]
    pub sqlx_logging: bool,
    /// Number of workers
    #[serde(default = "default_workers")]
    pub workers: usize,
}

fn default_sqlx_logging() -> bool {
    true
}

fn default_workers() -> usize {
    available_parallelism().unwrap().into()
}
