pub mod app;
pub mod keystore;
pub mod opts;
pub mod tokens;
pub mod upstream;

use app::AuthApp;
use axum::{
    extract::Request,
    middleware::Next,
    response::Response,
    routing::{get, post},
};
use clap::Parser as _;
use h2c_client::{client_h2c, ClientConfig};
use h2c_server::{run_server_h2c, ServerConfig};
use hyper::{body::Body, HeaderMap, StatusCode};
use keystore::KeyStore;
use opts::{Config, Opts};
use rand::{rngs::StdRng, SeedableRng};
use std::sync::{Arc, LazyLock, Mutex};

pub static CONF: LazyLock<Config> = LazyLock::new(|| {
    let opts = Opts::parse();
    let conf_file = std::fs::read(opts.config_file).unwrap();
    serde_yml::from_slice(&conf_file).unwrap()
});

async fn requires_empty_body(
    _header: HeaderMap,
    request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    if request
        .body()
        .size_hint()
        .upper()
        .is_some_and(|size| size == 0)
    {
        Ok(next.run(request).await)
    } else {
        Err(StatusCode::BAD_REQUEST)
    }
}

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
    let client = client_h2c(CONF.credentials_api_addr.clone(), ClientConfig::default())
        .expect("failed to create h2c client");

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
            .route("/signin", get(app::signin))
            .route("/signup", get(app::signin)) // for different rate limiting count
            .layer(axum::middleware::from_fn(requires_empty_body))
            .with_state(app_state);

        run_server_h2c(&app, &CONF.bind, ServerConfig::default()).await
    })
}
