mod error_responses;
mod handler;
mod openai;
mod openai_chat;
mod opts;
mod parser;
mod tokenizer;
mod upstreams;

use async_openai::config::OpenAIConfig;
use axum::{body::Body, extract::DefaultBodyLimit, routing::post};
use clap::Parser as _;
use h2c_client::H2cClient;
use handler::handle_chat_completion;
use opts::{Config, Opts};
use parser::io::RingBody;
use quic_proxy::{
    client::{
        config::{ProxyClientConfig, ProxyConfig},
        proxy_client, ProxyClient,
    },
    quic::client::{quinn_client, quinn_client_config, ClientAuthConfig},
};
use reqwest::{
    blocking::{Client, ClientBuilder},
    redirect::Policy,
};
use std::{
    sync::{Arc, LazyLock},
    time::Duration,
};
use tower_http::limit::RequestBodyLimitLayer;

pub type OpenaiClient = openai::client::Client<RingBody, ProxyClient<RingBody>, OpenAIConfig>;
pub const REQUEST_BODY_LIMIT: usize = 20 * 1024 * 1024; // 20MB
pub const REQUEST_MAX_FRAME_SIZE: u32 = 64 * 1024; // 64KB
pub const REQUEST_MAX_SEND_BUF_SIZE: usize = 128 * 1024; // 128KB
pub const IMAGE_URL_TIMEOUT: Duration = Duration::from_secs(5);
pub const IMAGE_MAX_FRAME_SIZE: Option<u32> = Some(16 * 1024);
pub const FILL_BUF_TIMEOUT: Duration = Duration::from_millis(500); // to prevent malicious RAM attack.
pub const TEXT_BYTES_CAP: usize = 2048 * 1024; // we can have at most 2MB of text message.
pub const JSON_MAX_DEPTH: usize = 32;
pub const JSON_BUFFER_LIMIT: usize = 1024 * 1024; //  we limit json parser limit to 1MB.

pub static CONF: LazyLock<Config> = LazyLock::new(|| {
    let opts = Opts::parse();
    let conf_file = std::fs::read(opts.config_file).unwrap();
    serde_yml::from_slice(&conf_file).unwrap()
});
pub static API_KEY: LazyLock<String> = LazyLock::new(|| {
    let api_key = std::fs::read_to_string(&CONF.api_key_file).unwrap();
    api_key.trim().to_string()
});
pub static BLOCKING_CLIENT: LazyLock<Client> = LazyLock::new(|| {
    ClientBuilder::new()
        .timeout(IMAGE_URL_TIMEOUT)
        .http2_max_frame_size(IMAGE_MAX_FRAME_SIZE)
        .redirect(Policy::limited(5))
        .build()
        .expect("failed to build reqwest Client")
});

#[derive(Clone)]
pub struct AppState {
    openai_provider: Arc<OpenaiClient>,
    manager_client: Arc<H2cClient<Body>>,
}

fn main() -> std::io::Result<()> {
    env_logger::init();

    let rt = tokio::init_runtime(CONF.workers).expect("failed to build runtime");

    let proxy_client_config = ProxyClientConfig {
        proxy_config: ProxyConfig {
            proxy_server_addr: CONF.proxy_server_addr,
            proxy_server_name: CONF.proxy_server_name.clone(),
            target_host: CONF.target_host.clone(),
            target_port: CONF.target_port,
        },
        connection_config: Default::default(),
    };
    let quic_config = quinn_client_config(ClientAuthConfig {
        key: CONF.key.clone(),
        cert: CONF.cert.clone(),
    })?;

    rt.block_on(async move {
        let endpoint = quinn_client()?;
        {
            let http_client = proxy_client(&endpoint, quic_config, proxy_client_config)
                .await
                .expect("failed to init QUIC client");

            let mut openai_config = OpenAIConfig::default().with_api_key(API_KEY.as_str());
            if let Some(openai_base) = &CONF.openai_base {
                openai_config = openai_config.with_api_base(openai_base.to_string());
            }
            let open_ai_client = OpenaiClient::new(http_client, openai_config);

            let state = AppState {
                openai_provider: Arc::new(open_ai_client),
                manager_client: Arc::new(
                    h2c_client::client_h2c(CONF.manager_addr.clone(), Default::default())
                        .expect("failed to init h2c client"),
                ),
            };

            let app = axum::Router::new()
                .route("/chat/completions", post(handle_chat_completion))
                .layer(DefaultBodyLimit::disable())
                .layer(RequestBodyLimitLayer::new(REQUEST_BODY_LIMIT))
                .with_state(state);

            let server_config = h2c_server::ServerConfig {
                max_frame_size: Some(REQUEST_MAX_FRAME_SIZE),
                max_send_buf_size: REQUEST_MAX_SEND_BUF_SIZE,
                ..Default::default()
            };
            if let Err(e) = h2c_server::run_server_h2c(&app, &CONF.bind, server_config).await {
                log::error!("server error {e}");
            }
        }

        endpoint.wait_idle().await;
        std::io::Result::Ok(())
    })?;

    Ok(())
}
