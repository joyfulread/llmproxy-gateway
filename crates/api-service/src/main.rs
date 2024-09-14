//! This service provides the majority of the APIs for the frontend applications.

use std::sync::{Arc, LazyLock};

use auth::api_key::HMACKey;
use axum::body::Body;
use clap::Parser as _;
use h2c_client::H2cClient;
use opts::{Config, Opts};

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
    HMACKey::from_base64(api_key_secret.trim()).unwrap()
});

pub struct AppState {
    pub db_client: Arc<H2cClient<Body>>,
}

fn main() {
    println!("Hello, world!");
}
