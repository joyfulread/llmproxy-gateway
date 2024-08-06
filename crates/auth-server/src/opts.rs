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
    /// cookie domain.
    #[clap(short, long)]
    pub token_cookie_domain: Url,
    /// sign up api Url.
    #[clap(long)]
    pub signup_api: Url,
    /// sign in api Url.
    #[clap(long)]
    pub signin_api: Url,
    /// redis for k-v store.
    #[clap(long)]
    pub redis: Url,
}
