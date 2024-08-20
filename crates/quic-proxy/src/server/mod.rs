pub mod opts;

use crate::{error::Error, quic::stream::QuicStream, HOST_NAME_MAX, PING, SUCCESS};
use net_parse::Host;
use quinn::{Connection, Endpoint, Incoming, RecvStream};
use std::{net::SocketAddr, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{lookup_host, TcpStream},
    time::timeout,
};

/// Run the server loop, handle shutdown.
pub async fn run_proxy_server(
    endpoint: Endpoint,
    quic_connect_timeout: Duration,
    tcp_connect_timeout: Duration,
    grace_period: Option<Duration>,
) -> std::io::Result<()> {
    // shutdown signal
    let shutdown_tx = shutdown_signal();
    // connection counter
    let (close_tx, close_rx) = tokio::sync::watch::channel(());

    // main loop
    log::info!("server running");
    proxy_server_loop(
        endpoint,
        quic_connect_timeout,
        tcp_connect_timeout,
        &close_rx,
        &shutdown_tx,
    )
    .await;

    // shutdown procedure: wait for connections to finish
    drop(close_rx);
    // wait for all connections to close
    log::info!(
        "waiting for {} task(s) to finish",
        close_tx.receiver_count()
    );
    if let Some(grace_period) = grace_period {
        let _ = timeout(grace_period, close_tx.closed()).await;
    }
    let remaining = close_tx.receiver_count();
    if remaining > 0 {
        log::warn!("failed to close all connections, remaining {}", remaining);
    }
    Ok(())
}

async fn proxy_server_loop(
    endpoint: Endpoint,
    quic_connect_timeout: Duration,
    tcp_connect_timeout: Duration,
    close_rx: &tokio::sync::watch::Receiver<()>,
    shutdown_tx: &tokio::sync::watch::Sender<()>,
) {
    loop {
        let Some(incoming) = (tokio::select! {
            biased;
            incoming = endpoint.accept() => incoming,
            _ = shutdown_tx.closed() => break,
        }) else {
            break;
        };

        let shutdown_tx = shutdown_tx.clone();
        let close_rx = close_rx.clone();
        tokio::spawn(async move {
            let (conn, addr) =
                match timeout(quic_connect_timeout, server_conn_handshake(incoming)).await {
                    Ok(Some(conn)) => conn,
                    Ok(None) => return,
                    Err(_) => {
                        log::warn!("connection timeout");
                        return;
                    }
                };
            log::info!("got new connection to {}", addr);
            loop {
                let (s, r) = tokio::select! {
                    biased;
                    stream = conn.accept_bi() => match stream {
                        Ok(sr) => sr,
                        Err(e) => {
                            log::info!("bidi stream closed: {e}");
                            break;
                        },
                    },
                    _ = shutdown_tx.closed() => break,
                };
                let quic_connection = QuicStream { s, r };
                let close_rx = close_rx.clone();
                tokio::spawn(proxy_to_addr(
                    quic_connection,
                    addr,
                    tcp_connect_timeout,
                    close_rx,
                ));
            }
            drop(close_rx);
        });
    }
}

/// Attempt to connect to the ip address upon new bidi stream.
/// Send back whether the connection is successful.
async fn proxy_to_addr(
    mut quic_connection: QuicStream,
    addr: SocketAddr,
    tcp_connect_timeout: Duration,
    close_rx: tokio::sync::watch::Receiver<()>,
) {
    let mut tcp_stream = match timeout(
        tcp_connect_timeout,
        tcp_conn_handshake(&mut quic_connection, addr),
    )
    .await
    {
        Ok(Ok(tcp_stream)) => tcp_stream,
        Ok(Err(e)) => {
            log::error!("error making tcp connection {e:?}");
            drop(close_rx);
            return;
        }
        Err(_) => {
            log::error!("timeout making tcp connection");
            drop(close_rx);
            return;
        }
    };

    log::info!("start proxying new tcp stream");

    if let Err(e) = tokio::io::copy_bidirectional(&mut tcp_stream, &mut quic_connection).await {
        log::info!("bidirectional copy closed: {e}");
    }

    log::debug!("quic stream dropped");
    drop(close_rx);
}

async fn tcp_conn_handshake(
    quic_connection: &mut QuicStream,
    addr: SocketAddr,
) -> Result<TcpStream, Error> {
    // read the ping message
    match quic_connection.read_u8().await {
        Ok(ping) => {
            if ping != PING {
                return Err(Error::WrongPingValue);
            }
        }
        Err(e) => {
            return Err(Error::IoError(e));
        }
    };
    match TcpStream::connect(addr).await {
        Ok(s) => {
            let _ = quic_connection.write_i32(SUCCESS).await;
            Ok(s)
        }
        Err(e) => {
            let error = Error::IoError(e);
            let _ = quic_connection.write_i32(error.as_i32()).await;
            Err(error)
        }
    }
}

/// Receive the proxied host from client.
/// Send back whether the host is successfully resolved.
async fn server_conn_handshake(incoming: Incoming) -> Option<(Connection, SocketAddr)> {
    let conn = match incoming.await {
        Ok(conn) => conn,
        Err(e) => {
            log::error!("incoming connection error: {}", e);
            return None;
        }
    };
    let (mut s, r) = match conn.accept_bi().await {
        Ok(conn) => conn,
        Err(e) => {
            log::error!("incoming connection error: {}", e);
            return None;
        }
    };
    match resolve_addr(r).await {
        Ok(addr) => {
            let _ = s.write_i32(SUCCESS).await;
            Some((conn, addr))
        }
        Err(e) => {
            let _ = s.write_i32(e.as_i32()).await;
            None
        }
    }
}

/// Parse host name and resolve address.
async fn resolve_addr(mut r: RecvStream) -> Result<SocketAddr, Error> {
    let mut bytes = [0u8; HOST_NAME_MAX];
    let host_len = r.read_u8().await.unwrap() as usize;
    if host_len > HOST_NAME_MAX {
        return Err(Error::HostNameTooLong);
    }
    if r.read_exact(&mut bytes[0..host_len]).await.is_err() {
        return Err(Error::IncompleteHostName);
    }
    let Ok(port) = r.read_u16().await else {
        return Err(Error::IncompleteHostName);
    };
    let host = std::str::from_utf8(&bytes[0..host_len]).map_err(|e| {
        log::error!("error parsing host name: {}", e);
        Error::HostNameError
    })?;
    let host = Host::try_from(host).map_err(|e| {
        log::error!("error parsing host name: {}", e);
        Error::HostNameError
    })?;

    // DNS lookup
    let mut addr = lookup_host((host.0.as_str(), port)).await.map_err(|e| {
        log::error!("error looking up host {} :{}", host.0, e);
        Error::DnsLookupError
    })?;
    let Some(addr) = addr.next() else {
        return Err(Error::DnsLookupError);
    };
    Ok(addr)
}

/// listen to shutdown signals, get `sender.closed()` if signaled.
fn shutdown_signal() -> tokio::sync::watch::Sender<()> {
    let (signal_tx, signal_rx) = tokio::sync::watch::channel(());
    tokio::spawn(async move {
        let ctrl_c = async {
            tokio::signal::ctrl_c()
                .await
                .expect("failed to install Ctrl+C handler");
        };

        #[cfg(unix)]
        let terminate = async {
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .expect("failed to install signal handler")
                .recv()
                .await;
        };

        #[cfg(not(unix))]
        let terminate = std::future::pending::<()>();

        tokio::select! {
            biased;
            _ = ctrl_c => {},
            _ = terminate => {},
        }

        log::info!("received graceful shutdown signal. Telling tasks to shutdown");
        drop(signal_rx);
    });
    signal_tx
}
