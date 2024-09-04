//! All server related code
use axum::{body::Body, Router};
use hyper::{body::Incoming, Request};
use hyper_util::rt::{TokioExecutor, TokioIo, TokioTimer};
use net_parse::SocketAddr;
use std::{
    fs::{self, Permissions},
    future::poll_fn,
    io,
    os::unix::{self, fs::PermissionsExt as _},
    time::Duration,
};
use tokio::{
    net::{TcpListener, UnixListener},
    time::timeout,
};
use tower::{Service, ServiceExt as _};

pub struct ServerConfig {
    pub max_h2_streams: Option<u32>,
    pub graceful_shutdown: Option<Duration>,
    pub h2_keep_alive_timeout: Duration,
    pub h2_keep_alive_interval: Option<Duration>,
    pub max_frame_size: Option<u32>,
    pub max_send_buf_size: usize,
}

const DEFAULT_GRACEFUL_SHUTDOWN: Option<Duration> = Some(Duration::from_secs(15));
const DEFAULT_MAX_H2_STREAMS: Option<u32> = Some(128);
const DEFAULT_H2_KEEP_ALIVE_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_H2_KEEP_ALIVE_INTERVAL: Option<Duration> = Some(Duration::from_secs(60));
const DEFAULT_MAX_FRAME_SIZE: Option<u32> = None;
const DEFAULT_MAX_SEND_BUF_SIZE: usize = 400 * 1024;

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            max_h2_streams: DEFAULT_MAX_H2_STREAMS,
            graceful_shutdown: DEFAULT_GRACEFUL_SHUTDOWN,
            h2_keep_alive_timeout: DEFAULT_H2_KEEP_ALIVE_TIMEOUT,
            h2_keep_alive_interval: DEFAULT_H2_KEEP_ALIVE_INTERVAL,
            max_frame_size: DEFAULT_MAX_FRAME_SIZE,
            max_send_buf_size: DEFAULT_MAX_SEND_BUF_SIZE,
        }
    }
}

#[derive(Clone, Copy)]
struct H2Config {
    h2_keep_alive_timeout: Duration,
    h2_keep_alive_interval: Option<Duration>,
    max_h2_streams: Option<u32>,
    max_frame_size: Option<u32>,
    max_send_buf_size: usize,
}

pub fn bind_unix_socket(addr: &unix::net::SocketAddr) -> io::Result<UnixListener> {
    let Some(path) = addr.as_pathname() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "unix addr must have name",
        ));
    };
    // remove existing socket file
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    // if parent directory does not exist, create it
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, Permissions::from_mode(0o777))?;
    Ok(listener)
}

/// run the server loop, handle shudown.
pub async fn run_server_h2c(
    app: &Router,
    bind: &SocketAddr,
    config: ServerConfig,
) -> io::Result<()> {
    // attempt to bind to address

    let h2_config = H2Config {
        h2_keep_alive_timeout: config.h2_keep_alive_timeout,
        h2_keep_alive_interval: config.h2_keep_alive_interval,
        max_h2_streams: config.max_h2_streams,
        max_frame_size: config.max_frame_size,
        max_send_buf_size: config.max_send_buf_size,
    };

    // shutdown signal
    let shutdown_tx = shutdown_signal();
    // connection counter
    let (close_tx, close_rx) = tokio::sync::watch::channel(());

    // main loop
    log::info!("server running");
    match bind {
        SocketAddr::Inet(addr) => {
            let tcp_listener = TcpListener::bind(addr).await?;
            server_loop_h2c(&tcp_listener, &shutdown_tx, &close_rx, app, h2_config).await;
            // stop accepting new connections during shutdown periods
            drop(tcp_listener);
        }
        SocketAddr::Unix(addr) => {
            let Some(path) = addr.as_pathname() else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "unix addr must have name",
                ));
            };
            // remove existing socket file
            if path.exists() {
                std::fs::remove_file(path)?;
            }
            // if parent directory does not exist, create it
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let uds_listener = bind_unix_socket(addr)?;
            server_loop_uds_h2c(&uds_listener, &shutdown_tx, &close_rx, app, h2_config).await;
            // stop accepting new connections during shutdown periods
            drop(uds_listener);
        }
    }

    // graceful shutdown process

    // shutdown procedure: wait for connections to finish
    drop(close_rx);
    // wait for all connections to close
    log::info!(
        "waiting for {} task(s) to finish",
        close_tx.receiver_count()
    );
    if let Some(grace_period) = config.graceful_shutdown {
        let _ = timeout(grace_period, close_tx.closed()).await;
    }
    let remaining = close_tx.receiver_count();
    if remaining > 0 {
        log::warn!("failed to close all connections, remaining {}", remaining);
    }
    Ok(())
}

/// run the server loop, no tls, handle shudown.
async fn server_loop_h2c(
    tcp_listener: &TcpListener,
    shutdown_tx: &tokio::sync::watch::Sender<()>,
    close_rx: &tokio::sync::watch::Receiver<()>,
    app: &Router,
    config: H2Config,
) {
    loop {
        let new_conn = tokio::select! {
            biased;
            conn = tcp_listener.accept() => conn,
            _ = shutdown_tx.closed() => break,
        };

        let (conn, addr) = match new_conn {
            Ok(conn) => conn,
            Err(err) => {
                handle_accept_error(err).await;
                continue;
            }
        };

        log::debug!("new connection from {}", addr);

        let app = app.clone();
        let close_rx = close_rx.clone();
        tokio::spawn(handle_conn_h2c(app, TokioIo::new(conn), close_rx, config));
    }
}

/// run the server loop, no tls, handle shudown.
async fn server_loop_uds_h2c(
    unix_listener: &UnixListener,
    shutdown_tx: &tokio::sync::watch::Sender<()>,
    close_rx: &tokio::sync::watch::Receiver<()>,
    app: &Router,
    config: H2Config,
) {
    loop {
        let new_conn = tokio::select! {
            biased;
            conn = unix_listener.accept() => conn,
            _ = shutdown_tx.closed() => break,
        };

        let (conn, addr) = match new_conn {
            Ok(conn) => conn,
            Err(err) => {
                handle_accept_error(err).await;
                continue;
            }
        };

        log::debug!(
            "new connection from unix:{}",
            if addr.is_unnamed() {
                "<unamed>"
            } else {
                addr.as_pathname()
                    .and_then(|path| path.to_str())
                    .unwrap_or_default()
            }
        );

        let app = app.clone();
        let close_rx = close_rx.clone();
        tokio::spawn(handle_conn_h2c(app, TokioIo::new(conn), close_rx, config));
    }
}

/// serve an incoming connection.
async fn handle_conn_h2c<I: hyper::rt::Read + hyper::rt::Write + Unpin + Send + 'static>(
    app: Router,
    stream: I,
    close_rx: tokio::sync::watch::Receiver<()>,
    config: H2Config,
) {
    let mut make_service = app.into_make_service();

    poll_fn(|cx| <_ as tower::Service<Request<Body>>>::poll_ready(&mut make_service, cx))
        .await
        .unwrap_or_else(|err| match err {});

    let tower_service = make_service
        .call(&stream)
        .await
        .unwrap_or_else(|err| match err {})
        .map_request(|req: Request<Incoming>| req.map(Body::new));

    let hyper_service = hyper_util::service::TowerToHyperService::new(tower_service);

    if let Err(err) = hyper_util::server::conn::auto::Builder::new(TokioExecutor::new())
        .http2_only()
        .http2()
        .keep_alive_timeout(config.h2_keep_alive_timeout)
        .keep_alive_interval(config.h2_keep_alive_interval)
        .max_concurrent_streams(config.max_h2_streams)
        .max_frame_size(config.max_frame_size)
        .max_send_buf_size(config.max_send_buf_size)
        .timer(TokioTimer::new())
        .serve_connection(stream, hyper_service)
        .await
    {
        // skip tls UnexpectedEof:
        // https://docs.rs/rustls/latest/rustls/manual/_03_howto/index.html#unexpected-eof
        if !err
            .downcast_ref::<io::Error>()
            .is_some_and(|e| e.kind() == io::ErrorKind::UnexpectedEof)
        {
            log::debug!("error serving connection: {}", err)
        }
    }

    log::debug!("connection dropped");

    // decrease connection counter
    drop(close_rx);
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

/// [From `hyper::Server` in 0.14](https://github.com/hyperium/hyper/blob/v0.14.27/src/server/tcp.rs#L186)
///
/// > A possible scenario is that the process has hit the max open files
/// > allowed, and so trying to accept a new connection will fail with
/// > `EMFILE`. In some cases, it's preferable to just wait for some time, if
/// > the application will likely close some files (or connections), and try
/// > to accept the connection again. If this option is `true`, the error
/// > will be logged at the `error` level, since it is still a big deal,
/// > and then the listener will sleep for 1 second.
///
/// hyper allowed customizing this but axum does not.
async fn handle_accept_error(err: io::Error) {
    if !is_connection_error(&err) {
        log::error!("accept error: {err}");
        tokio::time::sleep(Duration::from_secs(1)).await;
    }

    // [From `hyper::Server` in 0.14](https://github.com/hyperium/hyper/blob/v0.14.27/src/server/tcp.rs#L186)
    //
    // > A possible scenario is that the process has hit the max open files
    // > allowed, and so trying to accept a new connection will fail with
    // > `EMFILE`. In some cases, it's preferable to just wait for some time, if
    // > the application will likely close some files (or connections), and try
    // > to accept the connection again. If this option is `true`, the error
    // > will be logged at the `error` level, since it is still a big deal,
    // > and then the listener will sleep for 1 second.
    //
    // hyper allowed customizing this but axum does not.
    log::error!("accept error: {err}");
    tokio::time::sleep(Duration::from_secs(1)).await;
}

#[inline]
fn is_connection_error(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::ConnectionRefused
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::ConnectionReset
    )
}
