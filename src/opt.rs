use clap::Parser;
use std::path::PathBuf;

/// Command-line options
///
/// Call `Opt::from_args()` to build this object from the process's command line arguments.
#[derive(Parser, Debug, Default)]
#[clap(name = "basic", long_about = None)]
pub struct Opt {
    /// Whether this server should try to upgrade from a running old server
    #[clap(
        short,
        long,
        help = "This is the base set of command line arguments for a pingora-based service",
        long_help = None
    )]
    pub upgrade: bool,

    /// Whether this server should run in the background
    #[clap(short, long)]
    pub daemon: bool,

    /// Not actually used. This flag is there so that the server is not upset seeing this flag
    /// passed from `cargo test` sometimes
    #[clap(long, hide = true)]
    pub nocapture: bool,

    /// Test the configuration and exit
    ///
    /// When this flag is set, calling `server.bootstrap()` will exit the process without errors
    ///
    /// This flag is useful for upgrading service where the user wants to make sure the new
    /// service can start before shutting down the old server process.
    #[clap(
        short,
        long,
        help = "This flag is useful for upgrading service where the user wants \
                to make sure the new service can start before shutting down \
                the old server process.",
        long_help = None
    )]
    pub test: bool,

    /// The path to the configuration file.
    ///
    /// See [`pingora_core::server::configuration::ServerConf`]
    /// for more details of the configuration file.
    #[clap(short, long, help = "The path to the configuration file.", long_help = None)]
    pub conf: Option<String>,

    /// Configuration file that specifies routing.
    ///
    /// See [`crate::config::ProxyConfig`] for more.
    #[clap(short, long, help = "The path to the proxy configuration file.", long_help = None)]
    pub proxy_conf: PathBuf,
}

impl From<Opt> for Option<pingora_core::prelude::Opt> {
    fn from(val: Opt) -> Self {
        Some(pingora_core::prelude::Opt {
            upgrade: val.upgrade,
            daemon: val.daemon,
            nocapture: val.nocapture,
            test: val.test,
            conf: val.conf,
        })
    }
}
