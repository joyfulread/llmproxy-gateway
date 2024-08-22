pub mod credentials;
pub mod is_valid;
pub mod opts;
pub mod signin;
pub mod signup;

use axum::{body::Body, routing::post};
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

pub static CONF: LazyLock<Config> = LazyLock::new(|| {
    let opts = Opts::parse();
    let conf_file = std::fs::read(opts.config_file).unwrap();
    serde_yml::from_slice(&conf_file).unwrap()
});
static SIGNIN_PRIVATE_KEY: LazyLock<auth::EncodingKey> =
    LazyLock::new(|| auth::load_encoding_key(&CONF.signin_private_key).unwrap());

#[derive(Clone)]
pub struct AppState {
    pub key_store: Arc<KeyStore>,
    pub db_client: Arc<H2cClient<Body>>,
    pub email_client: Arc<H2cClient<Body>>,
    pub rng: Arc<Mutex<StdRng>>,
}

fn main() -> io::Result<()> {
    env_logger::init();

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

        let db_client = client_h2c(CONF.db_query_addr.clone(), ClientConfig::default())
            .expect("failed to create h2c client");

        let email_client = client_h2c(CONF.email_service_addr.clone(), ClientConfig::default())
            .expect("failed to create mailer");

        let app_state = AppState {
            key_store,
            db_client: Arc::new(db_client),
            email_client: Arc::new(email_client),
            rng: Arc::new(Mutex::new(StdRng::from_entropy())),
        };

        let app = axum::Router::new()
            .route("/credentials", post(credentials::credentials)) // this is internal
            .route("/signin/email", post(signin_email_password))
            .route("/signup/email", post(email_signup))
            .route("/signup/verify_email", post(email_signup_verify))
            .with_state(app_state);

        run_server_h2c(&app, &CONF.bind, ServerConfig::default()).await
    })
}
