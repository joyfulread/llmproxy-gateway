use clap::Parser as _;
use h2c_server::run_server_h2c;
use keystore::KeyStore;
use opts::{Config, Opts};
use sea_orm::{ConnectOptions, Database, DatabaseConnection};
use std::{sync::LazyLock, time::Duration};

mod opts;

pub static CONF: LazyLock<Config> = LazyLock::new(|| {
    let opts = Opts::parse();
    let conf_file = std::fs::read(opts.config_file).unwrap();
    serde_yml::from_slice(&conf_file).unwrap()
});

#[derive(Clone)]
pub struct AppState {
    pub db: DatabaseConnection,
    pub keystore: KeyStore,
}

fn main() -> std::io::Result<()> {
    env_logger::init();

    let db_options = db_options();

    let rt = tokio::init_runtime(CONF.workers).expect("failed to start runtime");

    rt.block_on(async {
        let db = Database::connect(db_options)
            .await
            .expect("failed to conncet to database");
        let keystore = KeyStore::new(&CONF.redis)
            .await
            .expect("failed to coonect to redis");

        let app = axum::Router::new().with_state(AppState { db, keystore });

        run_server_h2c(&app, &CONF.bind, Default::default()).await
    })
}

fn db_options() -> ConnectOptions {
    let mut db_options: ConnectOptions = (&*CONF.db_conn).into();
    db_options
        .sqlx_logging(true)
        .sqlx_slow_statements_logging_settings(log::LevelFilter::Warn, Duration::from_millis(100));
    if !CONF.sqlx_logging {
        db_options.sqlx_logging_level(log::LevelFilter::Off);
    }
    db_options
}
