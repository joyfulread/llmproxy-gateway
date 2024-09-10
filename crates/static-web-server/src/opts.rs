use clap::Parser;
use net_parse::SocketAddr;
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
    /// Path to the root dir.
    pub root: PathBuf,
    /// Fallback page.
    pub fallback: PathBuf,
    #[serde(default = "default_append_index_html_on_directories")]
    pub append_index_html_on_directories: bool,
    /// Number of runtime threads.
    #[serde(default = "default_workers")]
    pub workers: usize,
}

fn default_append_index_html_on_directories() -> bool {
    true
}

fn default_workers() -> usize {
    2
}
