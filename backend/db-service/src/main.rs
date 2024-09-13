use axum::routing::{get, post};
use clap::Parser as _;
use h2c_server::run_server_h2c;
use opts::{Config, Opts};
use sea_orm::{ConnectOptions, Database};
use std::sync::LazyLock;
use user::{check_email_exist, check_user, create_user};

mod opts;
mod user;

pub static CONF: LazyLock<Config> = LazyLock::new(|| {
    let opts = Opts::parse();
    let conf_file = std::fs::read(opts.config_file).unwrap();
    serde_yml::from_slice(&conf_file).unwrap()
});

fn main() -> std::io::Result<()> {
    env_logger::init();

    let rt = tokio::init_runtime(CONF.workers).expect("failed to start runtime");

    let mut db_options: ConnectOptions = (&*CONF.db_conn)
        .try_into()
        .expect("failed to parse db connection string");
    db_options.sqlx_logging(CONF.sqlx_logging);

    rt.block_on(async {
        let db = Database::connect(db_options)
            .await
            .expect("failed to conncet to database");

        let app = axum::Router::new()
            .nest(
                "/internal",
                axum::Router::new()
                    .route("/email", get(check_email_exist))
                    .route("/user", post(create_user).get(check_user)),
            )
            .with_state(db);

        run_server_h2c(&app, &CONF.bind, Default::default()).await
    })
}
