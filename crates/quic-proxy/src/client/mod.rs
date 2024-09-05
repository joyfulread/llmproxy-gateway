pub mod config;
pub mod connection;
pub mod connector;

use crate::{error::Error, quic::stream::QuicStream, HOST_NAME_MAX, SUCCESS};
use config::{ProxyClientConfig, ProxyConfig};
use connector::{ProxyConnectionMaker, ProxyConnector};
use hyper::body::Body;
use hyper_util::{
    client::legacy::Client,
    rt::{TokioExecutor, TokioTimer},
};
use quinn::ConnectionError;
use std::sync::Mutex;
use std::{sync::Arc, time::Duration};
use tokio::task::JoinHandle;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    time::sleep,
};

pub struct ProxyClient<B> {
    pub(crate) inner: Client<ProxyConnector, B>,
    health_check: JoinHandle<()>,
}

impl<B> Drop for ProxyClient<B> {
    fn drop(&mut self) {
        self.health_check.abort();
    }
}

/// Initialize a proxy client for a specific target host.
pub async fn proxy_client<B>(
    endpoint: &quinn::Endpoint,
    quic_config: quinn::ClientConfig,
    config: ProxyClientConfig,
) -> Result<ProxyClient<B>, Error>
where
    B: Body + Send,
    B::Data: Send,
{
    let connection_maker = ProxyConnectionMaker {
        endpoint: endpoint.clone(),
        quic_config,
        proxy_config: config.proxy_config,
        quic_connect_timeout: config.connection_config.quic_connect_timeout,
        health_check_gap: config.connection_config.health_check_gap,
    };
    let connection = Arc::new(Mutex::new(Some(connection_maker.connect().await?)));
    let health_check = spawn_health_check(connection_maker, connection.clone());
    let h2_config = config.connection_config.h2_config;
    let inner = hyper_util::client::legacy::Client::builder(TokioExecutor::new())
        .timer(TokioTimer::new())
        .pool_timer(TokioTimer::new())
        .http2_keep_alive_while_idle(h2_config.h2_keep_alive_while_idle)
        .http2_keep_alive_interval(h2_config.h2_keep_alive_interval)
        .http2_keep_alive_timeout(h2_config.h2_keep_alive_timeout)
        .http2_adaptive_window(h2_config.h2_adaptive_window)
        .http2_initial_connection_window_size(h2_config.h2_initial_connection_window_size)
        .http2_initial_stream_window_size(h2_config.h2_initial_stream_window_size)
        .http2_max_frame_size(h2_config.h2_max_frame_size)
        .build(ProxyConnector {
            tcp_connect_timeout: config.connection_config.tcp_connect_timeout,
            inner: connection,
        });
    Ok(ProxyClient {
        inner,
        health_check,
    })
}

fn spawn_health_check(
    reconnector: ProxyConnectionMaker,
    connection: Arc<Mutex<Option<quinn::Connection>>>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            // health check sleep
            sleep(reconnector.health_check_gap).await;

            // check connection state
            let Some(conn) = connection.lock().unwrap().as_ref().cloned() else {
                log::error!("QUIC client health check should NEVER get None connection");
                continue;
            };

            let should_restart = conn
                .close_reason()
                .is_some_and(|reason| !matches!(reason, ConnectionError::LocallyClosed));

            if !should_restart {
                log::debug!(
                    "health check succeed, connection path stats: {:?}",
                    conn.stats().path
                );
                continue;
            }

            // health check failed, close, drop, and reconnect.
            conn.close(0u8.into(), b"");
            drop(connection.lock().unwrap().take());

            log::warn!("Unhealthy connection dropped, start reconnection process");
            loop {
                log::warn!(
                    "Will try to reconnect after {} secs",
                    reconnector.health_check_gap.as_secs()
                );
                sleep(reconnector.health_check_gap).await;
                if let Ok(new_conn) = reconnector.connect().await {
                    log::info!("Proxy connection becomes healthy");
                    connection.lock().unwrap().replace(new_conn);
                    break;
                }
            }
        }
    })
}

/// Each connection has a fixed host, whose name is sent
/// upon connection.
async fn connect_quic_handshake(
    endpoint: &quinn::Endpoint,
    quic_config: &quinn::ClientConfig,
    proxy_config: &ProxyConfig,
) -> Result<quinn::Connection, Error> {
    let conn = loop {
        let log_connect_err = |e| {
            log::error!("error making QUIC connection {e}");
            Error::ConnectionError
        };
        match endpoint
            .connect_with(
                quic_config.clone(),
                proxy_config.proxy_server_addr,
                &proxy_config.proxy_server_name,
            )
            .map_err(log_connect_err)?
            .await
        {
            Ok(conn) => {
                log::warn!(
                    "Successfully connected to proxy server: {}",
                    proxy_config.proxy_server_addr
                );
                break conn;
            }
            Err(e) => {
                log::warn!(
                    "failed to connect to {}, retrying: {}",
                    proxy_config.proxy_server_addr,
                    e
                );
                sleep(Duration::from_secs(1)).await;
            }
        }
    };
    let (s, r) = conn.open_bi().await.map_err(|e| Error::IoError(e.into()))?;
    let mut quic_stream = QuicStream { s, r };
    if proxy_config.target_host.len() > HOST_NAME_MAX {
        return Err(Error::HostNameTooLong);
    }
    quic_stream
        .write_u8(proxy_config.target_host.len() as u8)
        .await
        .map_err(|e| {
            log::error!("error sending host name len {e}");
            Error::IoError(e)
        })?;
    quic_stream
        .write_all(proxy_config.target_host.as_bytes())
        .await
        .map_err(|e| {
            log::error!("error sending host name body {e}");
            Error::IoError(e)
        })?;
    quic_stream
        .write_u16(proxy_config.target_port)
        .await
        .map_err(|e| {
            log::error!("error sending host port {e}");
            Error::IoError(e)
        })?;
    let code = quic_stream.read_i32().await.map_err(|e| {
        log::error!("error reading connect handshake response {e}");
        Error::IoError(e)
    })?;
    if code == SUCCESS {
        Ok(conn)
    } else {
        Err(Error::from_i32(code))
    }
}
