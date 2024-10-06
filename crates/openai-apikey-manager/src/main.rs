mod apikey_queue;
mod handler;
mod key_tracing;
mod opts;

use apikey_queue::ApiKeyQueue;
use axum::routing::{get, post};
use clap::Parser as _;
use endpoints::{KEY_MANAGER_GET_API_KEY, KEY_MANAGER_UPDATE_RATE_LIMIT};
use h2c_server::{run_server_h2c, ServerConfig};
use keystore::KeyStore;
use openai_apikey_manager::OpenAiCredential;
use opts::{Config, Opts};
use std::sync::LazyLock;

pub static CONF: LazyLock<Config> = LazyLock::new(|| {
    let opts = Opts::parse();
    let conf_file = std::fs::read(opts.config_file).unwrap();
    serde_yml::from_slice(&conf_file).unwrap()
});
pub static API_KEY_LIST: LazyLock<Vec<OpenAiCredential>> = LazyLock::new(|| {
    let api_key_file = std::fs::read(&CONF.apikey_list).expect("failed to open apikey list");
    serde_yml::from_slice(&api_key_file).unwrap()
});
pub const DEFAULT_KEY_REUSE_PERIOD: u64 = 5 * 60;

#[derive(Clone)]
struct App {
    key_queue: ApiKeyQueue,
    redis: KeyStore,
}

fn main() -> std::io::Result<()> {
    env_logger::init();

    // init api state
    let key_queue =
        apikey_queue::ApiKeyQueue::init(&API_KEY_LIST).expect("failed to init api state");

    // init runtime
    let rt = tokio::init_runtime(CONF.workers).expect("failed to start runtime");

    rt.block_on(async move {
        let app = App {
            key_queue,
            redis: KeyStore::new(&CONF.redis)
                .await
                .expect("failed to init redis"),
        };

        let app = axum::Router::new()
            .route(KEY_MANAGER_GET_API_KEY.path(), get(handler::get_api_key))
            .route(
                KEY_MANAGER_UPDATE_RATE_LIMIT.path(),
                post(handler::update_rate_limit),
            )
            .with_state(app);

        run_server_h2c(&app, &CONF.bind, ServerConfig::default()).await
    })
}
