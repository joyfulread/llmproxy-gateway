pub mod accounts;
pub mod app;
pub mod keystore;
pub mod opts;
pub mod tokens;

use actix_web::{web, App, HttpServer};
use app::{health, refresh, signin, signout, signup, AuthApp};
use clap::Parser as _;
use keystore::KeyStore;
use opts::{Config, Opts};
use rand::{rngs::StdRng, SeedableRng};
use std::sync::{LazyLock, Mutex};

pub static CONF: LazyLock<Config> = LazyLock::new(|| {
    let opts = Opts::parse();
    let conf_file = std::fs::read(opts.config_file).unwrap();
    serde_yml::from_slice(&conf_file).unwrap()
});

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    env_logger::init();

    let access_private_key = auth::load_encoding_key(&CONF.access_private_key)
        .expect("Failed to load access private key");
    let refresh_private_key = auth::load_encoding_key(&CONF.refresh_private_key)
        .expect("Failed to load refresh private key");
    let key_store = KeyStore::new(&CONF.redis)
        .await
        .expect("Failed to connect to Redis");
    let client = reqwest::ClientBuilder::new()
        .no_proxy()
        .build()
        .expect("Failed to build reqwest client");
    let app_data = web::Data::new(AuthApp {
        access_private_key,
        refresh_private_key,
        key_store,
        signup_api: CONF.signup_api.clone(),
        signin_api: CONF.signin_api.clone(),
        client,
        rng: Mutex::new(StdRng::from_entropy()),
    });

    let server = HttpServer::new(move || {
        App::new()
            .app_data(app_data.clone())
            .service(refresh)
            .service(signin)
            .service(signout)
            .service(signup)
            .service(health)
    })
    .workers(CONF.workers);

    match &CONF.bind.0 {
        gateway::SocketAddr::Inet(addr) => server.bind_auto_h2c(addr)?.run().await,
        gateway::SocketAddr::Unix(addr) => {
            let uds_path = addr.as_pathname().map_or_else(
                || {
                    Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "unix socks address should have path name",
                    ))
                },
                Ok,
            )?;
            // if parent directory does not exist, create it
            if let Some(parent) = uds_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            server.bind_uds(uds_path)?.run().await
        }
    }
}
