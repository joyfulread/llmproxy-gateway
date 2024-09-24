mod cli;
use std::process::exit;

use clap::Parser as _;
use cli::Cli;
use migration::sea_orm::{ConnectOptions, DatabaseConnection, SqlxMySqlConnector};
use sqlx::{Executor as _, MySqlConnection, Pool};

#[tokio::main]
async fn main() {
    let cli = Cli::parse();

    let url = cli
        .database_url
        .expect("Environment variable 'DATABASE_URL' not set");

    let db = &connect(&url)
        .await
        .expect("Fail to acquire database connection");

    sea_orm_migration::cli::run_migrate(migration::Migrator, db, cli.command, cli.verbose)
        .await
        .unwrap_or_else(|error| {
            eprintln!("{error}");
            exit(1);
        });
}

async fn connect(url: &str) -> Result<DatabaseConnection, sqlx::Error> {
    type DB = sqlx::MySql;
    let sqlx_options: sqlx::pool::PoolOptions<DB> = ConnectOptions::new(url)
        .to_owned()
        .sqlx_pool_options()
        .after_connect(|conn: &mut MySqlConnection, _meta| {
            Box::pin(async move {
                conn.execute("SET time_zone = SYSTEM;").await?;
                Ok(())
            })
        });
    let sqlx_pool: Pool<DB> = sqlx_options.connect(url).await?;
    Ok(SqlxMySqlConnector::from_sqlx_mysql_pool(sqlx_pool))
}
