use std::path::PathBuf;

use clap::Parser;
use reqwest::Url;

#[derive(Parser, Debug)]
#[clap(name = "basic", long_about = None)]
pub struct Opts {
    /// The binding address for auth-server.
    #[clap(
        short,
        long,
        help = "Support both tcp and unix socket, recommend uds",
        long_help = None
    )]
    pub bind_address: gateway::SocketAddr,
    /// Path to the access private key.
    #[clap(short, long)]
    pub access_private_key: PathBuf,
    /// Path to the refresh private key.
    #[clap(short, long)]
    pub refresh_private_key: PathBuf,
    /// auth_server_domain.
    #[clap(short, long)]
    pub auth_server_domain: Url,
    /// sign up api Url.
    #[clap(long)]
    pub signup_api: Url,
    /// sign in api Url.
    #[clap(long)]
    pub signin_api: Url,
    /// redis for k-v store.
    #[clap(long)]
    pub redis: Url,
    #[clap(long)]
    #[clap(default_value = "2")]
    pub workers: usize,
}
