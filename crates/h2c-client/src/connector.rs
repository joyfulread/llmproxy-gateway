use std::{future::Future, io, pin::Pin, task::Poll};

use hyper::{
    rt::{Read, Write},
    Uri,
};
use hyper_util::{
    client::legacy::connect::{Connected, Connection},
    rt::TokioIo,
};
use tokio::net::{TcpStream, UnixStream};

#[derive(Clone)]
pub struct H2cConnector {
    pub(crate) addr: net_parse::SocketAddr,
}

impl tower::Service<Uri> for H2cConnector {
    type Response = H2cConnection;
    type Error = io::Error;
    type Future = Pin<Box<dyn Future<Output = io::Result<H2cConnection>> + Send>>;

    fn poll_ready(&mut self, _: &mut std::task::Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, _req: Uri) -> Self::Future {
        let addr = self.addr.clone();
        Box::pin(async move {
            let stream = match addr {
                net_parse::SocketAddr::Inet(addr) => {
                    H2cConnection::Tcp(TokioIo::new(TcpStream::connect(addr).await?))
                }
                net_parse::SocketAddr::Unix(addr) => {
                    let path = addr.as_pathname().map_or_else(
                        || {
                            Err(std::io::Error::new(
                                std::io::ErrorKind::InvalidInput,
                                "uds address must not be unnamed",
                            ))
                        },
                        Ok,
                    )?;
                    H2cConnection::Unix(TokioIo::new(UnixStream::connect(path).await?))
                }
            };
            Ok(stream)
        })
    }
}

pub enum H2cConnection {
    Unix(TokioIo<UnixStream>),
    Tcp(TokioIo<TcpStream>),
}

impl Connection for H2cConnection {
    fn connected(&self) -> Connected {
        Connected::new().negotiated_h2()
    }
}

impl Read for H2cConnection {
    fn poll_read(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: hyper::rt::ReadBufCursor<'_>,
    ) -> std::task::Poll<Result<(), std::io::Error>> {
        match &mut self.get_mut() {
            H2cConnection::Unix(io) => Pin::new(io).poll_read(cx, buf),
            H2cConnection::Tcp(io) => Pin::new(io).poll_read(cx, buf),
        }
    }
}

impl Write for H2cConnection {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<Result<usize, std::io::Error>> {
        match &mut self.get_mut() {
            H2cConnection::Unix(io) => Pin::new(io).poll_write(cx, buf),
            H2cConnection::Tcp(io) => Pin::new(io).poll_write(cx, buf),
        }
    }

    fn poll_flush(
        self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), std::io::Error>> {
        match &mut self.get_mut() {
            H2cConnection::Unix(io) => Pin::new(io).poll_flush(cx),
            H2cConnection::Tcp(io) => Pin::new(io).poll_flush(cx),
        }
    }

    fn poll_shutdown(
        self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), std::io::Error>> {
        match &mut self.get_mut() {
            H2cConnection::Unix(io) => Pin::new(io).poll_shutdown(cx),
            H2cConnection::Tcp(io) => Pin::new(io).poll_shutdown(cx),
        }
    }
}
