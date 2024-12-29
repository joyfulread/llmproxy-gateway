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
use exch_rate::ExchangeRate;
use h2c_client::H2cClient;
use h2c_server::run_server_h2c;
use handlers::{
    create_api_key, delete_api_key, get_account_info, get_api_key, get_daily_usage,
    get_transactions, list_payment, topup_account_cb, topup_account_mobile, topup_account_qr,
    topup_api_key, update_api_key,
};
use opts::{Config, Opts, PaymentConfig};
use policy::{delete_apikey_cooldown::DeleteApiKeyCoolDown, service_fee::ServiceFeePolicyTiers};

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
pub static PAYMENT_CONFIG: LazyLock<PaymentConfig> = LazyLock::new(|| {
    let conf_file = std::fs::read(&CONF.payment_config).unwrap();
    serde_yml::from_slice(&conf_file).unwrap()
});
pub static PAYMENT_CREATE_ORDER: LazyLock<String> =
    LazyLock::new(|| CONF.payment_create_order.to_string());
pub static PAYMENT_CREATE_ORDER_MOBILE: LazyLock<String> =
    LazyLock::new(|| CONF.payment_create_order_mobile.to_string());
pub static PAYMENT_CALLBACK: LazyLock<String> = LazyLock::new(|| CONF.payment_callback.to_string());
pub const EXCH_REFRESH_RATE: Duration = Duration::from_secs(3600);
pub const REQWEST_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct AppState {
    pub db_client: Arc<H2cClient<Body>>,
    pub email_client: Arc<H2cClient<Body>>,
    pub http_client: Arc<reqwest::Client>,
    pub delete_apikey_cooldown: DeleteApiKeyCoolDown,
    pub service_fee_policy: Arc<ServiceFeePolicyTiers>,
    pub exch_rate: ExchangeRate,
}

fn main() -> std::io::Result<()> {
    env_logger::init();

    let rt = tokio::init_runtime(CONF.workers).expect("failed to start runtime");

    let delete_apikey_cooldown = DeleteApiKeyCoolDown::from_reader(
        std::fs::File::open(&CONF.delete_apikey_cooldown)
            .expect("failed to open concurrency policy"),
    )
    .expect("failed to load concurrency policy");

    let service_fee_policy = Arc::new(
        ServiceFeePolicyTiers::from_reader(
            std::fs::File::open(&CONF.service_fee_policy)
                .expect("failed to open service fee policy"),
        )
        .expect("failed to load service fee policy"),
    );

    let http_client = Arc::new(
        reqwest::Client::builder()
            .timeout(REQWEST_TIMEOUT)
            .build()
            .expect("failed to build http client"),
    );

    let db_client = Arc::new(
        h2c_client::client_h2c(CONF.db_query_addr.clone(), Default::default())
            .expect("failed to create db client"),
    );

    let email_client = Arc::new(
        h2c_client::client_h2c(CONF.email_service_addr.clone(), Default::default())
            .expect("failed to create mailer"),
    );

    rt.block_on(async move {
        let exch_rate = ExchangeRate::init(
            http_client.as_ref().clone(),
            &PAYMENT_CONFIG.exchange_rate_api_key,
            EXCH_REFRESH_RATE,
        )
        .await
        .expect("failed to init exchange rate");

        let state = AppState {
            db_client,
            http_client,
            email_client,
            delete_apikey_cooldown,
            service_fee_policy,
            exch_rate,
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
            .route("/daily_usage", post(get_daily_usage))
            .route("/transactions", post(get_transactions))
            .route("/topup_qr", post(topup_account_qr))
            .route("/topup_mobile", post(topup_account_mobile))
            .route("/payment", post(list_payment))
            .layer(middleware::from_fn(auth_middleware));

        let app = axum::Router::new()
            .nest("/api", protected_api)
            .route("/_cb", post(topup_account_cb))
            .with_state(state);

        run_server_h2c(&app, &CONF.bind, Default::default()).await
    })
}
