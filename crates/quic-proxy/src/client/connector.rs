use crate::{error::Error, quic::stream::QuicStream, PING, SUCCESS};
use hyper::{
    rt::{Read, Write},
    Uri,
};
use hyper_util::{
    client::legacy::connect::{self, Connected},
    rt::TokioIo,
};
use net_parse::Host;
use quinn::rustls::{pki_types::ServerName, ClientConfig};
use std::{future::Future, io, pin::Pin, sync::Arc, task::Poll, time::Duration};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    time::timeout,
};
use tokio_rustls::{client::TlsStream, TlsConnector};

use super::ALPN_H2;

#[derive(Clone)]
pub struct ProxyConnector {
    pub host: Arc<Host>,
    pub tls_client_config: Arc<ClientConfig>,
    pub timeout: Duration,
    pub inner: quinn::Connection,
}
pub struct ProxyConnection(TokioIo<TlsStream<QuicStream>>);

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
        let tls_client_config = self.tls_client_config.clone();
        let host = self.host.clone();
        Box::pin(async move {
            match timeout(
                conn_timeout,
                connect_tcp_handshake(&connection, tls_client_config, host),
            )
            .await
            {
                Ok(tcp_result) => tcp_result,
                Err(_) => Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "connection timeout",
                )),
            }
        })
    }
}

async fn connect_tcp_handshake(
    connection: &quinn::Connection,
    tls_client_config: Arc<ClientConfig>,
    host: Arc<Host>,
) -> Result<ProxyConnection, io::Error> {
    let (mut s, mut r) = connection.open_bi().await?;
    s.write_u8(PING).await?;
    let code = r.read_i32().await?;
    let stream = if code == SUCCESS {
        QuicStream { s, r }
    } else {
        let error = Error::from_i32(code);
        return match error {
            Error::IoError(e) => Err(e),
            e => Err(io::Error::new(io::ErrorKind::Other, format!("{e:?}"))),
        };
    };
    let connector = TlsConnector::from(tls_client_config);
    let sni = ServerName::try_from(host.0.to_string())
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, format!("{e}")))?;
    let stream = connector.connect(sni, stream).await?;
    Ok(ProxyConnection(TokioIo::new(stream)))
}

impl connect::Connection for ProxyConnection {
    fn connected(&self) -> connect::Connected {
        if self
            .0
            .inner()
            .get_ref()
            .1
            .alpn_protocol()
            .is_some_and(|alpn| alpn == ALPN_H2)
        {
            Connected::new().negotiated_h2()
        } else {
            Connected::new()
        }
    }
}

impl Read for ProxyConnection {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: hyper::rt::ReadBufCursor<'_>,
    ) -> Poll<Result<(), std::io::Error>> {
        Pin::new(&mut self.get_mut().0).poll_read(cx, buf)
    }
}

impl Write for ProxyConnection {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> Poll<Result<usize, std::io::Error>> {
        Pin::new(&mut self.get_mut().0).poll_write(cx, buf)
    }

    fn poll_flush(
        self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> Poll<Result<(), std::io::Error>> {
        Pin::new(&mut self.get_mut().0).poll_flush(cx)
    }

    fn poll_shutdown(
        self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> Poll<Result<(), std::io::Error>> {
        Pin::new(&mut self.get_mut().0).poll_shutdown(cx)
    }
}
