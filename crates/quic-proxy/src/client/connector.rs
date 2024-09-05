use crate::{error::Error, quic::stream::QuicStream};
use hyper::Uri;
use hyper_util::rt::TokioIo;
use std::{
    future::Future,
    io,
    pin::Pin,
    sync::{Arc, Mutex},
    task::Poll,
    time::Duration,
};
use tokio::time::timeout;

use super::{config::ProxyConfig, connect_quic_handshake, connection::ProxyConnection};

/// This struct allows creating a new
/// QUIC connection (which is heavier)
/// then creating quic stream.
#[derive(Clone)]
pub struct ProxyConnectionMaker {
    pub endpoint: quinn::Endpoint,
    pub quic_config: quinn::ClientConfig,
    pub proxy_config: ProxyConfig,
    pub quic_connect_timeout: Duration,
    pub health_check_gap: Duration,
}

impl ProxyConnectionMaker {
    pub async fn connect(&self) -> Result<quinn::Connection, Error> {
        let connect_handshake =
            connect_quic_handshake(&self.endpoint, &self.quic_config, &self.proxy_config);
        match timeout(self.quic_connect_timeout, connect_handshake).await {
            Ok(Ok(conn)) => Ok(conn),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(Error::ConnectHandshakeTimeout),
        }
    }
}

#[derive(Clone)]
pub struct ProxyConnector {
    pub tcp_connect_timeout: Duration,
    pub inner: Arc<Mutex<Option<quinn::Connection>>>,
}

impl tower::Service<Uri> for ProxyConnector {
    type Response = ProxyConnection;
    type Error = io::Error;
    type Future = Pin<Box<dyn Future<Output = io::Result<ProxyConnection>> + Send>>;

    fn poll_ready(&mut self, _: &mut std::task::Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, _req: Uri) -> Self::Future {
        let conn_timeout = self.tcp_connect_timeout;
        let connection = self.inner.clone();
        Box::pin(async move {
            let Some(connection) = connection.lock().unwrap().as_ref().cloned() else {
                return Err(io::Error::new(
                    io::ErrorKind::ConnectionRefused,
                    "server down, retry later",
                ));
            };
            match timeout(conn_timeout, connect(&connection)).await {
                Ok(tcp_result) => tcp_result,
                Err(_) => Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "connection timeout",
                )),
            }
        })
    }
}

/// client openbi -> server tcp handshake with target -> client tls handshake with target
async fn connect(connection: &quinn::Connection) -> Result<ProxyConnection, io::Error> {
    let (s, r) = connection.open_bi().await?;
    let stream = QuicStream { s, r };
    Ok(ProxyConnection {
        inner: TokioIo::new(stream),
    })
}
