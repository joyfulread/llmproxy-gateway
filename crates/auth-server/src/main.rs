pub mod app;
pub mod keystore;
pub mod opts;
pub mod tokens;
pub mod upstream;

use app::AuthApp;
use axum::routing::post;
use clap::Parser as _;
use client_server::server::{run_server_h2c, ServerConfig};
use isahc::{
    config::{Configurable, Dialer, VersionNegotiation},
    HttpClientBuilder,
};
use keystore::KeyStore;
use net_parse::SocketAddr;
use opts::{Config, Opts};
use rand::{rngs::StdRng, SeedableRng};
use std::sync::{Arc, LazyLock, Mutex};

pub static CONF: LazyLock<Config> = LazyLock::new(|| {
    let opts = Opts::parse();
    let conf_file = std::fs::read(opts.config_file).unwrap();
    serde_yml::from_slice(&conf_file).unwrap()
});

fn main() -> std::io::Result<()> {
    env_logger::init();

    let access_private_key = Arc::new(
        auth::load_encoding_key(&CONF.access_private_key)
            .expect("Failed to load access private key"),
    );
    let refresh_private_key = Arc::new(
        auth::load_encoding_key(&CONF.refresh_private_key)
            .expect("Failed to load refresh private key"),
    );
    let dialer = match &CONF.credentials_api_addr {
        SocketAddr::Inet(addr) => Dialer::ip_socket(*addr),
        SocketAddr::Unix(addr) => {
            Dialer::unix_socket(addr.as_pathname().expect("unix socket must be named"))
        }
    };
    let client = HttpClientBuilder::new()
        .proxy(None)
        .dial(dialer)
        .version_negotiation(VersionNegotiation::http2())
        .build()
        .expect("Failed to build reqwest client");

    // init runtime
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(CONF.workers)
        .build()
        .expect("failed to start runtime");

    rt.block_on(async move {
        let key_store = Arc::new(
            KeyStore::new(&CONF.redis)
                .await
                .expect("Failed to connect to Redis"),
        );

        let app_state = AuthApp {
            access_private_key,
            refresh_private_key,
            key_store,
            credentials_api_path: CONF.credentials_api_path.clone(),
            client,
            rng: Arc::new(Mutex::new(StdRng::from_entropy())),
        };

        let app = axum::Router::new()
            .route("/refresh", post(app::refresh).delete(app::signout))
            .route("/signin", post(app::signin))
            .route("/signup", post(app::signin)) // for different rate limiting count
            .with_state(app_state);

        run_server_h2c(&app, &CONF.bind, ServerConfig::default()).await
    })
}
