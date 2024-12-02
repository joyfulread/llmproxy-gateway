mod dns;
pub mod opts;

use crate::{quic::stream::QuicStream, SUCCESS};
use dns::resolve_addr;
use opts::NsResolveOptions;
use quinn::{
    rustls::{self, pki_types::ServerName},
    Connection, Endpoint, Incoming,
};
use rustls_platform_verifier::ConfigVerifierExt as _;
use std::{io, net::SocketAddr, sync::Arc, time::Duration};
use tokio::{io::AsyncWriteExt, net::TcpStream, sync::watch, time::timeout};
use tokio_rustls::TlsConnector;

/// Run the server loop, handle shutdown.
pub async fn run_proxy_server(
    endpoint: Endpoint,
    quic_connect_timeout: Duration,
    tcp_connect_timeout: Duration,
    grace_period: Option<Duration>,
    ns_options: NsResolveOptions,
) -> std::io::Result<()> {
    // shutdown signal
    let shutdown_txn = shutdown_signal();
    // connection counter
    let (close_txn, close_rx) = tokio::sync::watch::channel(());

    // main loop
    log::info!("server running");
    proxy_server_loop(
        endpoint,
        quic_connect_timeout,
        tcp_connect_timeout,
        &close_rx,
        &shutdown_txn,
        ns_options,
    )
    .await;

    // shutdown procedure: wait for connections to finish
    drop(close_rx);
    // wait for all connections to close
    log::info!(
        "waiting for {} task(s) to finish",
        close_txn.receiver_count()
    );
    if let Some(grace_period) = grace_period {
        let _ = timeout(grace_period, close_txn.closed()).await;
    }
    let remaining = close_txn.receiver_count();
    if remaining > 0 {
        log::warn!("failed to close all connections, remaining {}", remaining);
    }
    Ok(())
}

/// loop per endpoint for new connections.
async fn proxy_server_loop(
    endpoint: Endpoint,
    quic_connect_timeout: Duration,
    tcp_connect_timeout: Duration,
    close_rx: &tokio::sync::watch::Receiver<()>,
    shutdown_txn: &tokio::sync::watch::Sender<()>,
    ns_options: NsResolveOptions,
) {
    // tls config
    let tls_config = tls_config();
    loop {
        let Some(incoming) = (tokio::select! {
            biased;
            incoming = endpoint.accept() => incoming,
            _ = shutdown_txn.closed() => break,
        }) else {
            break;
        };

        let tls_config = tls_config.clone();
        let close_rx = close_rx.clone();
        let shutdown_txn = shutdown_txn.clone();
        tokio::spawn(handle_incoming(
            quic_connect_timeout,
            tcp_connect_timeout,
            incoming,
            tls_config,
            close_rx,
            shutdown_txn,
            ns_options,
        ));
    }
}

/// loop per connection for new streams
async fn handle_incoming(
    quic_connect_timeout: Duration,
    tcp_connect_timeout: Duration,
    incoming: Incoming,
    tls_config: Arc<rustls::ClientConfig>,
    close_rx: tokio::sync::watch::Receiver<()>,
    shutdown_txn: tokio::sync::watch::Sender<()>,
    ns_options: NsResolveOptions,
) {
    let (conn, sni, mut addr) = match timeout(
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

    // handle new streams.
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
            // dns refresh
            addr_changed = addr.changed() => {
                if addr_changed.is_err() {
                    // this should never happen, since proxy_server_loop
                    // initiates watch channel close by dropping `addr` receiver.
                    break;
                }
                latest_addr = *addr.borrow_and_update();
                continue;
            },
            _ = shutdown_txn.closed() => break,
        };
        let quic_connection = QuicStream { s, r };
        let sni = sni.clone();
        let tls_config = tls_config.clone();
        let close_rx = close_rx.clone();
        tokio::spawn(proxy_to_addr(
            quic_connection,
            latest_addr,
            tcp_connect_timeout,
            sni,
            tls_config,
            close_rx,
        ));
    }
    drop(close_rx);
}

/// Attempt to connect to the ip address upon new bidi stream.
/// Send back whether the connection is successful.
async fn proxy_to_addr(
    mut quic_connection: QuicStream,
    addr: SocketAddr,
    tcp_connect_timeout: Duration,
    sni: ServerName<'static>,
    tls_config: Arc<rustls::ClientConfig>,
    close_rx: tokio::sync::watch::Receiver<()>,
) {
    let connect_task = async {
        let stream = TcpStream::connect(addr).await?;
        let tls_connector = TlsConnector::from(tls_config);
        let stream = tls_connector.connect(sni, stream).await;
        Result::<_, io::Error>::Ok(stream)
    };
    let mut tls_stream = match timeout(tcp_connect_timeout, connect_task).await {
        Ok(Ok(Ok(tls_stream))) => {
            if tls_stream
                .get_ref()
                .1
                .alpn_protocol()
                .is_none_or(|alpn| alpn != ALPN_H2)
            {
                log::debug!("alpn error, we only support h2");
                let _ = quic_connection.shutdown().await;
                drop(close_rx);
                return;
            }
            tls_stream
        }
        Ok(Ok(Err(e))) => {
            log::debug!("error making tls handshake: {}", e);
            let _ = quic_connection.shutdown().await;
            drop(close_rx);
            return;
        }
        Ok(Err(e)) => {
            log::debug!("error making tcp connection: {}", e);
            let _ = quic_connection.shutdown().await;
            drop(close_rx);
            return;
        }
        Err(_) => {
            log::error!("timeout making tcp connection");
            let _ = quic_connection.shutdown().await;
            drop(close_rx);
            return;
        }
    };

    log::info!("start proxying new tcp stream");

    if let Err(e) = tokio::io::copy_bidirectional(&mut tls_stream, &mut quic_connection).await {
        if e.kind() != io::ErrorKind::UnexpectedEof {
            log::warn!("bidirectional copy closed on error: {e}");
        } else {
            log::warn!("bidirectional copy closed");
        }
    }

    log::debug!("quic stream dropped");
    drop(close_rx);
}

/// Receive the target host name from client.
/// Send back whether the host is successfully resolved.
async fn server_conn_handshake(
    incoming: Incoming,
    options: NsResolveOptions,
) -> Option<(Connection, ServerName<'static>, watch::Receiver<SocketAddr>)> {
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
        Ok((sni, addr)) => {
            let _ = s.write_i32(SUCCESS).await;
            Some((conn, sni, addr))
        }
        Err(e) => {
            let _ = s.write_i32(e.as_i32()).await;
            None
        }
    }
}

/// listen to shutdown signals, get `sender.closed()` if signaled.
fn shutdown_signal() -> tokio::sync::watch::Sender<()> {
    let (signal_txn, signal_rx) = tokio::sync::watch::channel(());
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
    signal_txn
}

/// We only support http2 server for target.
const ALPN_H2: &[u8] = b"h2";
// const ALPN_H1: &[u8] = b"http/1.1";

/// Initialize a h2/h1 platform tls verifier.
fn tls_config() -> Arc<rustls::ClientConfig> {
    let mut config = rustls::ClientConfig::with_platform_verifier();
    config.alpn_protocols = vec![ALPN_H2.into()];
    Arc::new(config)
}
