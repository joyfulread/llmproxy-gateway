pub mod app;
pub mod handler;
pub mod opts;
pub mod tokens;

use app::AuthApp;
use auth::EncodingKey;
use axum::routing::{get, post};
use clap::Parser as _;
use h2c_server::{run_server_h2c, ServerConfig};
use keystore::KeyStore;
use opts::{Config, Opts};
use rand::{rngs::StdRng, SeedableRng};
use std::sync::{Arc, LazyLock, Mutex};

pub static CONF: LazyLock<Config> = LazyLock::new(|| {
    let opts = Opts::parse();
    let conf_file = std::fs::read(opts.config_file).unwrap();
    serde_yml::from_slice(&conf_file).unwrap()
});
pub static ACCESS_PRIVATE_KEY: LazyLock<EncodingKey> = LazyLock::new(|| {
    auth::load_encoding_key(&CONF.access_private_key).expect("Failed to load access private key")
});
pub static REFRESH_PRIVATE_KEY: LazyLock<EncodingKey> = LazyLock::new(|| {
    auth::load_encoding_key(&CONF.refresh_private_key).expect("Failed to load access private key")
});

fn main() -> std::io::Result<()> {
    env_logger::init();

    // init runtime
    let rt = tokio::init_runtime(CONF.workers).expect("failed to start runtime");

    rt.block_on(async move {
        let key_store = Arc::new(
            KeyStore::new(&CONF.redis)
                .await
                .expect("Failed to connect to Redis"),
        );

        let app_state = AuthApp {
            key_store,
            rng: Arc::new(Mutex::new(StdRng::from_entropy())),
        };

        let app = axum::Router::new()
            .route("/auth/refresh", post(handler::refresh))
            .route("/auth/signout", post(handler::signout))
            .route("/auth/signin", get(handler::signin))
            .with_state(app_state);

        run_server_h2c(&app, &CONF.bind, ServerConfig::default()).await
    })
}
