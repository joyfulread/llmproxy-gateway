pub mod captcha;
pub mod is_valid;
pub mod opts;
pub mod redirect;
pub mod signin;
pub mod signup;

use axum::{body::Body, extract::DefaultBodyLimit, routing::post};
use captcha::CAPTCHA_MAX_LEN;
use clap::Parser as _;
use h2c_client::{client_h2c, ClientConfig, H2cClient};
use h2c_server::{run_server_h2c, ServerConfig};
use keystore::KeyStore;
use opts::{Config, Opts};
use rand::{rngs::StdRng, SeedableRng as _};
use signin::signin_email_password;
use signup::{email_signup, email_signup_verify};
use std::{
    io,
    sync::{Arc, LazyLock, Mutex},
};
use tower_http::limit::RequestBodyLimitLayer;

pub static CONF: LazyLock<Config> = LazyLock::new(|| {
    let opts = Opts::parse();
    let conf_file = std::fs::read(opts.config_file).unwrap();
    serde_yml::from_slice(&conf_file).unwrap()
});
static CAPTCHA_SECRET: LazyLock<String> = LazyLock::new(|| {
    let captcha_secret = std::fs::read_to_string(&CONF.captcha_secret).unwrap();
    captcha_secret.trim().to_string()
});
static AUTH_PRIVATE_KEY: LazyLock<auth::EncodingKey> =
    LazyLock::new(|| auth::load_encoding_key(&CONF.auth_private_key).unwrap());
const BODY_LIMIT: usize = CAPTCHA_MAX_LEN + 512;

#[derive(Clone)]
pub struct AppState {
    pub key_store: Arc<KeyStore>,
    pub db_client: Arc<H2cClient<Body>>,
    pub email_client: Arc<H2cClient<Body>>,
    pub outgoing_client: Arc<reqwest::Client>,
    pub rng: Arc<Mutex<StdRng>>,
}

fn main() -> io::Result<()> {
    env_logger::init();

    // init runtime
    let rt = tokio::init_runtime(CONF.workers).expect("failed to start runtime");

    rt.block_on(async move {
        let key_store = Arc::new(
            KeyStore::new(&CONF.redis)
                .await
                .expect("Failed to connect to Redis"),
        );

        let db_client = client_h2c(CONF.db_query_addr.clone(), ClientConfig::default())
            .expect("failed to create h2c client");

        let email_client = client_h2c(CONF.email_service_addr.clone(), ClientConfig::default())
            .expect("failed to create mailer");

        let outgoing_client = reqwest::ClientBuilder::new()
            .tls_built_in_root_certs(true)
            .https_only(true)
            .build()
            .expect("failed to init outgoing client");

        let app_state = AppState {
            key_store,
            db_client: Arc::new(db_client),
            email_client: Arc::new(email_client),
            outgoing_client: Arc::new(outgoing_client),
            rng: Arc::new(Mutex::new(StdRng::from_entropy())),
        };

        let app = axum::Router::new()
            .route("/signin/email", post(signin_email_password))
            .route("/signup/email", post(email_signup))
            .route("/signup/verify_email", post(email_signup_verify))
            .layer(DefaultBodyLimit::disable())
            .layer(RequestBodyLimitLayer::new(BODY_LIMIT))
            .with_state(app_state);

        run_server_h2c(&app, &CONF.bind, ServerConfig::default()).await
    })
}
