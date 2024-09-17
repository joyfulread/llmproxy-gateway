use axum::body::Body;
use clap::Parser as _;
use h2c_client::H2cClient;
use h2c_server::{run_server_h2c, ServerConfig};
use keystore::KeyStore;
use opts::{Config, Opts};
use std::{
    sync::{Arc, LazyLock},
    time::Duration,
};

mod opts;

pub static CONF: LazyLock<Config> = LazyLock::new(|| {
    let opts = Opts::parse();
    let conf_file = std::fs::read(opts.config_file).unwrap();
    serde_yml::from_slice(&conf_file).unwrap()
});

#[derive(Clone)]
pub struct AppState {
    pub db_client: Arc<H2cClient<Body>>,
    pub keystore: KeyStore,
}

fn main() -> std::io::Result<()> {
    env_logger::init();

    let rt = tokio::init_runtime(CONF.workers).expect("failed to start runtime");

    let db_client = Arc::new(
        h2c_client::client_h2c(CONF.db_query_addr.clone(), Default::default())
            .expect("failed to create h2c client"),
    );

    rt.block_on(async {
        let keystore = KeyStore::new(&CONF.redis)
            .await
            .expect("failed to coonect to redis");

        let app = axum::Router::new().with_state(AppState {
            db_client,
            keystore,
        });

        let config = ServerConfig {
            graceful_shutdown: Some(Duration::from_secs(60)),
            ..Default::default()
        };
        run_server_h2c(&app, &CONF.bind, config).await
    })
}
