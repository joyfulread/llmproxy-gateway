pub mod opts;

use crate::{error::Error, quic::stream::QuicStream, CONNECT, HOST_NAME_MAX, PING, SUCCESS};
use net_parse::Host;
use opts::NsResolveOptions;
use quinn::{Connection, Endpoint, Incoming, RecvStream};
use std::{net::SocketAddr, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{lookup_host, TcpStream},
    sync::watch,
    time::{sleep, timeout},
};

/// Run the server loop, handle shutdown.
pub async fn run_proxy_server(
    endpoint: Endpoint,
    quic_connect_timeout: Duration,
    tcp_connect_timeout: Duration,
    grace_period: Option<Duration>,
    ns_options: NsResolveOptions,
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
        ns_options,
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
    ns_options: NsResolveOptions,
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
            let (conn, mut addr) = match timeout(
                quic_connect_timeout,
                server_conn_handshake(incoming, ns_options),
            )
            .await
            {
                Ok(Some(conn)) => conn,
                Ok(None) => return,
                Err(_) => {
                    log::warn!("connection timeout");
                    return;
                }
            };
            let mut latest_addr = *addr.borrow_and_update();
            log::info!("Connection addr resolves to {latest_addr}");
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
                    addr_changed = addr.changed() => {
                        if addr_changed.is_err() {
                            // this should never happen, since proxy_server_loop
                            // initiates watch channel close by dropping `addr` receiver.
                            break;
                        }
                        latest_addr = *addr.borrow_and_update();
                        continue;
                    },
                    _ = shutdown_tx.closed() => break,
                };
                let quic_connection = QuicStream { s, r };
                let close_rx = close_rx.clone();
                tokio::spawn(proxy_to_addr(
                    quic_connection,
                    latest_addr,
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
        Ok(Ok(Some(tcp_stream))) => tcp_stream,
        Ok(Ok(None)) => {
            log::debug!("Health check: PONG");
            drop(close_rx);
            return;
        }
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
) -> Result<Option<TcpStream>, Error> {
    // read the ping message
    match quic_connection.read_u8().await {
        Ok(code) => match code {
            CONNECT => {
                // continue on.
            }
            PING => {
                let _ = quic_connection.write_i32(SUCCESS).await;
                return Ok(None);
            }
            _ => return Err(Error::WrongConnectCode),
        },
        Err(e) => {
            return Err(Error::IoError(e));
        }
    };
    match TcpStream::connect(addr).await {
        Ok(s) => {
            let _ = quic_connection.write_i32(SUCCESS).await;
            Ok(Some(s))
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
async fn server_conn_handshake(
    incoming: Incoming,
    options: NsResolveOptions,
) -> Option<(Connection, watch::Receiver<SocketAddr>)> {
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
    match resolve_addr(r, options).await {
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
///
/// Returns a receiver that
async fn resolve_addr(
    mut r: RecvStream,
    options: NsResolveOptions,
) -> Result<watch::Receiver<SocketAddr>, Error> {
    let mut bytes = [0u8; HOST_NAME_MAX];
    let Ok(host_len) = r.read_u8().await else {
        return Err(Error::ConnectionError);
    };
    let host_len = host_len as usize;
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
    let Some(addr) = lookup_host((host.0.as_str(), port))
        .await
        .map_err(|e| {
            log::error!("error looking up host {} :{}", host.0, e);
            Error::DnsLookupError
        })?
        .next()
    else {
        return Err(Error::DnsLookupError);
    };

    Ok(spawn_dns_refresh(addr, options, host, port))
}

fn spawn_dns_refresh(
    initial_addr: SocketAddr,
    options: NsResolveOptions,
    host: Host,
    port: u16,
) -> watch::Receiver<SocketAddr> {
    let (tx, rx) = watch::channel(initial_addr);
    tokio::spawn(async move {
        loop {
            sleep(options.ns_refresh_duration).await;
            let mut retry = 0;
            let addr = loop {
                if retry >= options.ns_resolve_max_retry {
                    // max retry exceeded, end dns resolve task.
                    break None;
                }
                retry += 1;
                if let Some(addr) = lookup_host((host.0.as_str(), port))
                    .await
                    .ok()
                    .and_then(|mut addrs| addrs.next())
                {
                    log::info!("successfully resolved {} to {}", host.0, addr);
                    break Some(addr);
                }
                log::warn!(
                    "dns resolve of {} failed, will retry in {} sec ({}/{})",
                    host.0,
                    options.ns_resolve_retry_gap.as_secs(),
                    retry,
                    options.ns_resolve_max_retry
                );
                sleep(options.ns_resolve_retry_gap).await;
            };
            // if connection closed, stop DNS refresh task.
            if tx.is_closed() {
                break;
            }
            if let Some(addr) = addr {
                tx.send(addr).ok();
            }
        }
    });
    rx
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
