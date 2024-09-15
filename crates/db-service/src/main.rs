use account::get_account;
use axum::routing::{delete, get, post, put};
use clap::Parser as _;
use endpoints::*;
use h2c_server::run_server_h2c;
use opts::{Config, Opts};
use sea_orm::{ConnectOptions, Database, DatabaseConnection};
use std::{sync::LazyLock, time::Duration};
use user::{check_email_exist, check_user, create_user};

pub mod account;
pub mod apikey;
pub mod macros;
pub mod opts;
pub mod pending_transactions;
pub mod user;
pub mod utils;

pub static CONF: LazyLock<Config> = LazyLock::new(|| {
    let opts = Opts::parse();
    let conf_file = std::fs::read(opts.config_file).unwrap();
    serde_yml::from_slice(&conf_file).unwrap()
});

fn main() -> std::io::Result<()> {
    env_logger::init();

    let db_options = db_options();

    let rt = tokio::init_runtime(CONF.workers).expect("failed to start runtime");

    rt.block_on(async {
        let db = Database::connect(db_options)
            .await
            .expect("failed to conncet to database");

        print_transaction_timeout(&db).await;

        let app = axum::Router::new()
            // AUTH endpoints
            .route(DB_CHECK_EMAIL.path(), get(check_email_exist))
            .route(DB_USER.path(), post(create_user).get(check_user))
            // APIKEY endpoints
            .route(DB_CREATE_API_KEY.path(), post(apikey::create_main_api_key))
            .route(
                DB_CREATE_SUB_API_KEY.path(),
                post(apikey::create_sub_api_key),
            )
            .route(DB_LIST_API_KEY.path(), get(apikey::list_api_keys))
            .route(
                DB_GET_API_KEY_DETAILS.path(),
                get(apikey::get_api_key_details),
            )
            .route(
                DB_UPDATE_API_KEY_DETAILS.path(),
                get(apikey::update_api_key_details),
            )
            .route(DB_TOPUP_SUB_API_KEY.path(), put(apikey::topup_sub_api_key))
            .route(DB_DELETE_API_KEY.path(), delete(apikey::delete_api_key))
            // account
            .route(DB_GET_ACCOUNT.path(), get(get_account))
            // PROXY endpoints
            .route(
                DB_CREATE_PENDING_TRANSACTION.path(),
                post(pending_transactions::create_pending_transaction),
            )
            .with_state(db);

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

async fn print_transaction_timeout(db: &DatabaseConnection) {
    const SHOW_SESSION_VARIABLES: &str = "SHOW SESSION VARIABLES like '%transaction_timeout';";
    log::info!("{}", SHOW_SESSION_VARIABLES);
    let session_vars: Vec<(String, String)> = sea_orm::sqlx::query_as(SHOW_SESSION_VARIABLES)
        .fetch_all(db.get_mysql_connection_pool())
        .await
        .expect("failed to query session varaibles");

    for (name, value) in session_vars {
        log::info!("{name}: {value}");
    }
}
