mod connector;
#[cfg(feature = "axum-utils")]
pub mod utils;

use axum::response::IntoResponse;
use connector::H2cConnector;
use http_body_util::BodyExt;
use hyper::{
    body::{Body, Buf},
    StatusCode,
};
use hyper_util::{
    client::legacy::Client,
    rt::{TokioExecutor, TokioTimer},
};
use serde::de::DeserializeOwned;
use std::{any::type_name, time::Duration};

pub struct ClientConfig {
    h2_keep_alive_timeout: Duration,
    h2_keep_alive_interval: Option<Duration>,
}

const DEFAULT_H2_KEEP_ALIVE_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_H2_KEEP_ALIVE_INTERVAL: Option<Duration> = Some(Duration::from_secs(60));

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            h2_keep_alive_timeout: DEFAULT_H2_KEEP_ALIVE_TIMEOUT,
            h2_keep_alive_interval: DEFAULT_H2_KEEP_ALIVE_INTERVAL,
        }
    }
}

pub type H2cClient<B> = Client<H2cConnector, B>;

/// Starts an h2c client that makes http2-clear-text requests
/// to a fixed socket address (no DNS resolution).
pub fn client_h2c<B>(
    addr: net_parse::SocketAddr,
    config: ClientConfig,
) -> std::io::Result<H2cClient<B>>
where
    B: Body + Send,
    B::Data: Send,
{
    let client = hyper_util::client::legacy::Client::builder(TokioExecutor::new())
        .http2_only(true)
        .timer(TokioTimer::new())
        .http2_keep_alive_while_idle(true)
        .http2_keep_alive_timeout(config.h2_keep_alive_timeout)
        .http2_keep_alive_interval(config.h2_keep_alive_interval)
        .build(H2cConnector::new(addr)?);
    Ok(client)
}

/// Always use with a locally defined type for better error tracking!
pub async fn parse_json_rsp<T, B>(body: B) -> Result<T, axum::response::Response>
where
    T: DeserializeOwned,
    B: http_body::Body,
    B::Error: std::fmt::Display,
{
    let reader = match body.collect().await {
        Ok(data) => data.aggregate().reader(),
        Err(e) => {
            log::error!("failed to read body parsing {}: {}", type_name::<T>(), e);
            return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
        }
    };
    serde_json::from_reader(reader).map_err(|e| {
        log::error!("failed to parse json as {}: {}", type_name::<T>(), e);
        StatusCode::INTERNAL_SERVER_ERROR.into_response()
    })
}
