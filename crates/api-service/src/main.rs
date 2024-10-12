//! This service provides the majority of the APIs for the frontend applications.

use std::{
    sync::{Arc, LazyLock},
    time::Duration,
};

use auth::api_key::HMACKey;
use auth_middleware::auth_middleware;
use axum::{
    body::Body,
    middleware,
    routing::{get, post},
};
use clap::Parser as _;
use h2c_client::H2cClient;
use h2c_server::run_server_h2c;
use handlers::{
    create_api_key, delete_api_key, get_account_info, get_api_key, get_daily_usage,
    get_transactions, topup_api_key, update_api_key,
};
use opts::{Config, Opts};
use policy::delete_apikey_cooldown::DeleteApiKeyCoolDown;

pub mod auth_middleware;
pub mod handlers;
pub mod opts;

pub static CONF: LazyLock<Config> = LazyLock::new(|| {
    let opts = Opts::parse();
    let conf_file = std::fs::read(opts.config_file).unwrap();
    serde_yml::from_slice(&conf_file).unwrap()
});
pub static API_KEY_SECRET: LazyLock<HMACKey> = LazyLock::new(|| {
    let api_key_secret = std::fs::read_to_string(&CONF.api_key_secret).unwrap();
    HMACKey::from_base64(api_key_secret.replace('\n', "").trim()).unwrap()
});
pub const REQWEST_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct AppState {
    pub db_client: Arc<H2cClient<Body>>,
    pub http_client: Arc<reqwest::Client>,
    pub delete_apikey_cooldown: DeleteApiKeyCoolDown,
}

fn main() -> std::io::Result<()> {
    env_logger::init();

    let rt = tokio::init_runtime(CONF.workers).expect("failed to start runtime");

    let delete_apikey_cooldown = DeleteApiKeyCoolDown::from_reader(
        std::fs::File::open(&CONF.delete_apikey_cooldown)
            .expect("failed to open concurrency policy"),
    )
    .expect("failed to load concurrency policy");

    let http_client = Arc::new(
        reqwest::Client::builder()
            .timeout(REQWEST_TIMEOUT)
            .build()
            .expect("failed to build http client"),
    );

    let state = AppState {
        db_client: Arc::new(h2c_client::client_h2c(
            CONF.db_query_addr.clone(),
            Default::default(),
        )?),
        http_client,
        delete_apikey_cooldown,
    };

    let protected_api = axum::Router::new()
        .route(
            "/api_key",
            post(create_api_key)
                .get(get_api_key)
                .put(topup_api_key)
                .patch(update_api_key)
                .delete(delete_api_key),
        )
        .route("/account", get(get_account_info))
        .route("/daily_usage", get(get_daily_usage))
        .route("/transactions", get(get_transactions))
        .layer(middleware::from_fn(auth_middleware));

    let app = axum::Router::new()
        .nest("/api", protected_api)
        .with_state(state);

    rt.block_on(run_server_h2c(&app, &CONF.bind, Default::default()))
}
