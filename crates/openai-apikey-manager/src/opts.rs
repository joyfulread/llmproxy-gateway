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
    /// list of apikey
    pub apikey_list: PathBuf,
    /// redis for k-v store.
    pub redis: String,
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
