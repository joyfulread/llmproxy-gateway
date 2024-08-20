pub mod connector;

use crate::defaults::*;
use crate::{error::Error, quic::stream::QuicStream, HOST_NAME_MAX, SUCCESS};
use connector::ProxyConnector;
use hyper::body::Body;
use hyper_util::{
    client::legacy::Client,
    rt::{TokioExecutor, TokioTimer},
};
use net_parse::Host;
use quinn::rustls;
use std::{net::SocketAddr, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    time::{sleep, timeout},
};

const ALPN_H2: &[u8] = b"h2";
const ALPN_H1: &[u8] = b"http/1.1";

pub type ProxyClient<B> = Client<ProxyConnector, B>;

#[derive(Clone)]
pub struct ProxyClientConfig {
    /// Ip address of proxy server.
    pub proxy_server_addr: SocketAddr,
    /// Proxy server SNI.
    pub proxy_server_name: Host,
    /// Target host SNI (proxy server does DNS lookup).
    pub target_host: Host,
    /// The port of of target host (for DNS lookup).
    pub target_port: u16,
    /// Some timeout configurations.
    pub connection_config: ConnectionConfig,
}

#[derive(Clone)]
pub struct ConnectionConfig {
    /// timeout for quic connection
    pub quic_connect_timeout: Duration,
    /// timeout for remote tcp connection
    pub tcp_connect_timeout: Duration,
    /// h2 config
    pub h2_config: H2Config,
}

#[derive(Clone)]
pub struct H2Config {
    pub h2_keep_alive_timeout: Duration,
}

impl Default for ConnectionConfig {
    fn default() -> Self {
        Self {
            quic_connect_timeout: DEFAULT_QUIC_CONNECT_TIMEOUT,
            tcp_connect_timeout: DEFAULT_TCP_CONNECT_TIMEOUT,
            h2_config: Default::default(),
        }
    }
}

impl Default for H2Config {
    fn default() -> Self {
        Self {
            h2_keep_alive_timeout: DEFAULT_H2_KEEP_ALIVE_TIMEOUT,
        }
    }
}

/// Initialize a h2/h1 platform tls verifier.
pub fn tls_client_config() -> Arc<rustls::ClientConfig> {
    let mut config = rustls_platform_verifier::tls_config();
    config.alpn_protocols = vec![ALPN_H2.into(), ALPN_H1.into()];
    Arc::new(config)
}

/// Initialize a proxy client for a specific target host.
pub async fn proxy_client<B>(
    endpoint: &quinn::Endpoint,
    quic_config: quinn::ClientConfig,
    config: ProxyClientConfig,
    tls_client_config: Arc<rustls::ClientConfig>,
) -> Result<ProxyClient<B>, Error>
where
    B: Body + Send,
    B::Data: Send,
{
    let connect_handshake = connect_quic_handshake(
        endpoint,
        quic_config,
        config.proxy_server_addr,
        &config.proxy_server_name,
        &config.target_host,
        config.target_port,
    );
    let conn_config = config.connection_config;
    let connection = match timeout(conn_config.quic_connect_timeout, connect_handshake).await {
        Ok(Ok(conn)) => conn,
        Ok(Err(e)) => return Err(e),
        Err(_) => return Err(Error::ConnectHandshakeTimeout),
    };
    let client = hyper_util::client::legacy::Client::builder(TokioExecutor::new())
        .timer(TokioTimer::new())
        .http2_keep_alive_while_idle(true)
        .http2_keep_alive_interval(DEFAULT_H2_KEEP_ALIVE_INTERVAL)
        .http2_keep_alive_timeout(DEFAULT_H2_KEEP_ALIVE_TIMEOUT)
        .build(ProxyConnector {
            timeout: conn_config.tcp_connect_timeout,
            inner: connection,
            host: Arc::new(config.target_host),
            tls_client_config,
        });
    Ok(client)
}

async fn connect_quic_handshake(
    endpoint: &quinn::Endpoint,
    quic_config: quinn::ClientConfig,
    proxy_server_addr: SocketAddr,
    proxy_server_name: &Host,
    target_host: &Host,
    target_port: u16,
) -> Result<quinn::Connection, Error> {
    let conn = loop {
        let log_connect_err = |e| {
            log::error!("error making QUIC connection {e}");
            Error::ConnectionError
        };
        match endpoint
            .connect_with(quic_config.clone(), proxy_server_addr, proxy_server_name)
            .map_err(log_connect_err)?
            .await
        {
            Ok(conn) => {
                log::warn!("successfully connect to {}", proxy_server_addr);
                break conn;
            }
            Err(e) => {
                log::warn!(
                    "failed to connect to {}, retrying: {}",
                    proxy_server_addr,
                    e
                );
                sleep(Duration::from_secs(1)).await;
            }
        }
    };
    let (s, r) = conn.open_bi().await.map_err(|e| Error::IoError(e.into()))?;
    let mut quic_stream = QuicStream { s, r };
    if target_host.len() > HOST_NAME_MAX {
        return Err(Error::HostNameTooLong);
    }
    quic_stream
        .write_u8(target_host.len() as u8)
        .await
        .map_err(|e| {
            log::error!("error sending host name len {e}");
            Error::IoError(e)
        })?;
    quic_stream
        .write_all(target_host.as_bytes())
        .await
        .map_err(|e| {
            log::error!("error sending host name body {e}");
            Error::IoError(e)
        })?;
    quic_stream.write_u16(target_port).await.map_err(|e| {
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
