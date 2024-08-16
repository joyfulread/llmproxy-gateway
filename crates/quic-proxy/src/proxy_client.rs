use crate::{error::Error, quic::stream::QuicStream, HOST_NAME_MAX, PING, SUCCESS};
use hyper::{body::Body, Uri};
use hyper_util::{
    client::legacy::{connect, Client},
    rt::{TokioExecutor, TokioIo, TokioTimer},
};
use net_parse::Host;
use std::{future::Future, io, net::SocketAddr, pin::Pin, task::Poll, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    time::timeout,
};

#[derive(Clone)]
pub struct ProxyConnector {
    timeout: Duration,
    inner: quinn::Connection,
}
pub type ProxyConnection = TokioIo<QuicStream>;
pub type ProxyClient<B> = Client<ProxyConnector, B>;

pub struct H2Config {
    pub h2_keep_alive_timeout: Duration,
    pub h2_keep_alive_interval: Option<Duration>,
}

pub struct ProxyClientConfig {
    pub proxy_server_addr: SocketAddr,
    pub proxy_server_name: String,
    pub target_host: Host,
    /// timeout for quic connection
    pub quic_connect_timeout: Duration,
    /// timeout for remote tcp connection
    pub tcp_connect_timeout: Duration,
    pub h2_config: H2Config,
}

/// Initialize a proxy client for a specific target host.
pub async fn proxy_client<B>(
    endpoint: &quinn::Endpoint,
    quic_config: quinn::ClientConfig,
    config: &ProxyClientConfig,
) -> Result<ProxyClient<B>, Error>
where
    B: Body + Send,
    B::Data: Send,
{
    let connect_handshake = connect_quic_handshake(endpoint, quic_config, config);
    let connection = match timeout(config.quic_connect_timeout, connect_handshake).await {
        Ok(Ok(conn)) => conn,
        Ok(Err(e)) => return Err(e),
        Err(_) => return Err(Error::ConnectHandshakeTimeout),
    };
    let client = hyper_util::client::legacy::Client::builder(TokioExecutor::new())
        .http2_only(true)
        .timer(TokioTimer::new())
        .http2_keep_alive_timeout(config.h2_config.h2_keep_alive_timeout)
        .http2_keep_alive_interval(config.h2_config.h2_keep_alive_interval)
        .build(ProxyConnector {
            timeout: config.tcp_connect_timeout,
            inner: connection,
        });
    Ok(client)
}

impl tower::Service<Uri> for ProxyConnector {
    type Response = ProxyConnection;
    type Error = io::Error;
    type Future = Pin<Box<dyn Future<Output = io::Result<ProxyConnection>> + Send>>;

    fn poll_ready(&mut self, _: &mut std::task::Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, _req: Uri) -> Self::Future {
        let conn_timeout = self.timeout;
        let connection = self.inner.clone();
        Box::pin(async move {
            match timeout(conn_timeout, connect_tcp_handshake(&connection)).await {
                Ok(tcp_result) => tcp_result,
                Err(_) => Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "connection timeout",
                )),
            }
        })
    }
}

impl connect::Connection for QuicStream {
    fn connected(&self) -> connect::Connected {
        connect::Connected::new().negotiated_h2()
    }
}

async fn connect_tcp_handshake(
    connection: &quinn::Connection,
) -> Result<TokioIo<QuicStream>, io::Error> {
    let (mut s, mut r) = connection.open_bi().await?;
    s.write_u8(PING).await?;
    let code = r.read_i32().await?;
    if code == SUCCESS {
        Ok(TokioIo::new(QuicStream { s, r }))
    } else {
        let error = Error::from_i32(code);
        match error {
            Error::IoError(e) => Err(e),
            e => Err(io::Error::new(io::ErrorKind::Other, format!("{e:?}"))),
        }
    }
}

async fn connect_quic_handshake(
    endpoint: &quinn::Endpoint,
    quic_config: quinn::ClientConfig,
    config: &ProxyClientConfig,
) -> Result<quinn::Connection, Error> {
    let conn = endpoint
        .connect_with(
            quic_config,
            config.proxy_server_addr,
            &config.proxy_server_name,
        )
        .expect("no default client config (SHOULD NEVER HAPPEN)")
        .await
        .map_err(|e| Error::IoError(e.into()))?;
    let (s, r) = conn.open_bi().await.map_err(|e| Error::IoError(e.into()))?;
    let mut quic_stream = QuicStream { s, r };
    if config.target_host.len() > HOST_NAME_MAX {
        return Err(Error::HostNameTooLong);
    }
    quic_stream
        .write_u8(config.target_host.len() as u8)
        .await
        .map_err(|e| {
            log::error!("error sending host name len {e}");
            Error::IoError(e)
        })?;
    quic_stream
        .write_all(config.target_host.as_bytes())
        .await
        .map_err(|e| {
            log::error!("error sending host name body {e}");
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
