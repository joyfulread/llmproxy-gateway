use axum::routing::{delete, get, post, put};
use clap::Parser as _;
use endpoints::*;
use h2c_server::run_server_h2c;
use opts::{Config, Opts};
use pending_transactions::clean_pending_tx_older_than;
use policy::key_limit::KeyLimitPolicyTiers;
use sea_orm::{ConnectOptions, DatabaseConnection, SqlxMySqlConnector};
use sqlx::Pool;
use std::{sync::LazyLock, time::Duration};

pub mod account;
pub mod apikey;
pub mod macros;
pub mod opts;
pub mod payment;
pub mod pending_payment;
pub mod pending_transactions;
pub mod transactions;
pub mod user;
pub mod user_daily_usage;
pub mod utils;

pub static CONF: LazyLock<Config> = LazyLock::new(|| {
    let opts = Opts::parse();
    let conf_file = std::fs::read(opts.config_file).unwrap();
    serde_yml::from_slice(&conf_file).unwrap()
});

const PENDING_TX_TIMEOUT: chrono::Duration = chrono::Duration::minutes(5); // 5 minutes
const PENDING_TX_CLEANUP: Duration = Duration::from_secs(5 * 60); // 5 minutes
pub static KEY_LIMIT_POLICY: LazyLock<KeyLimitPolicyTiers> = LazyLock::new(|| {
    KeyLimitPolicyTiers::from_reader(
        std::fs::File::open(&CONF.key_limit_policy).expect("failed to open key limit policy"),
    )
    .expect("failed to load key limit policy")
});

fn main() -> std::io::Result<()> {
    env_logger::init();

    let rt = tokio::init_runtime(CONF.workers).expect("failed to start runtime");

    rt.block_on(async {
        let db = connect().await.expect("failed to conncet to database");

        spawn_pending_tx_gc(db.clone());

        let app = axum::Router::new()
            // USER endpoints
            .route(DB_CHECK_EMAIL.path(), get(user::check_email_exist))
            .route(
                DB_USER.path(),
                post(user::create_user).get(user::check_user),
            )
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
                put(apikey::update_api_key_details),
            )
            .route(DB_TOPUP_SUB_API_KEY.path(), put(apikey::topup_sub_api_key))
            .route(DB_DELETE_API_KEY.path(), delete(apikey::delete_api_key))
            // ACCOUNT endpoints
            .route(DB_GET_ACCOUNT.path(), get(account::get_account))
            .route(
                DB_GET_ACCUMULATED_TOPUP.path(),
                get(account::get_accumulated_topup),
            )
            // PAYMENT endpionts
            .route(
                DB_CREATE_PENDING_PAYMENT.path(),
                post(pending_payment::create_pending_payment),
            )
            .route(DB_FINALIZE_PAYMENT.path(), post(payment::finalize_payment))
            .route(DB_GET_PAYMENT.path(), get(payment::get_payment))
            .route(DB_GET_PAYMENT_BY_ID.path(), get(payment::get_payment_by_id))
            // USER DAILY USAGE endpoints
            .route(
                DB_GET_DAILY_USAGE.path(),
                get(user_daily_usage::get_daily_usage),
            )
            // PROXY endpoints
            .route(
                DB_CREATE_PENDING_TRANSACTION.path(),
                post(pending_transactions::create_pending_transaction),
            )
            .route(
                DB_REFUND_PENDING_TRANSACTION.path(),
                post(pending_transactions::refund_pending_transaction),
            )
            .route(
                DB_FREEZE_CREDIT.path(),
                post(pending_transactions::freeze_credit),
            )
            .route(
                DB_FINALIZE_TRANSACTION.path(),
                post(pending_transactions::finalize_transaction),
            )
            // TRANSACTIONS endpoints
            .route(
                DB_GET_TRANSACTIONS_BY_USER_ID.path(),
                get(transactions::get_transactions_by_user_id),
            )
            .route(
                DB_GET_TRANSACTIONS_BY_API_KEY.path(),
                get(transactions::get_transactions_by_api_key),
            )
            .with_state(db);

        run_server_h2c(&app, &CONF.bind, Default::default()).await
    })
}

// garbage collector for outdated pending transactions.
fn spawn_pending_tx_gc(db: DatabaseConnection) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(PENDING_TX_CLEANUP).await;
            if let Err(e) = clean_pending_tx_older_than(&db, PENDING_TX_TIMEOUT).await {
                log::error!("Error cleaning pending transactions: {}", e);
            }
        }
    });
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

async fn connect() -> Result<DatabaseConnection, sqlx::Error> {
    type DB = sqlx::MySql;
    let sqlx_options: sqlx::pool::PoolOptions<DB> = db_options().sqlx_pool_options();
    let sqlx_pool: Pool<DB> = sqlx_options.connect(&CONF.db_conn).await?;
    Ok(SqlxMySqlConnector::from_sqlx_mysql_pool(sqlx_pool))
}
