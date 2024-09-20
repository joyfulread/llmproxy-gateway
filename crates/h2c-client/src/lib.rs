mod connector;
#[cfg(feature = "axum-utils")]
pub mod utils;

use connector::H2cConnector;
use hyper::body::Body;
use hyper_util::{
    client::legacy::Client,
    rt::{TokioExecutor, TokioTimer},
};
use std::time::Duration;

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
