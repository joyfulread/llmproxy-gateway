//! All server related code
use axum::Router;
use gateway::SocketAddr;
use hyper::{body::Incoming, Request};
use hyper_util::rt::{TokioExecutor, TokioIo};
use std::time::Duration;
use tokio::{
    net::{TcpListener, UnixListener},
    time::timeout,
};
use tower::Service;

const GRACEFUL_SHUTDOWN: Duration = Duration::from_secs(15);

/// run the server loop, handle shudown.
pub async fn run_server_h2c(app: &Router, bind: &SocketAddr) -> std::io::Result<()> {
    // attempt to bind to address

    // shutdown signal
    let shutdown_tx = shutdown_signal();
    // connection counter
    let (close_tx, close_rx) = tokio::sync::watch::channel(());

    // main loop
    log::info!("server running");
    match bind {
        SocketAddr::Inet(addr) => {
            let tcp_listener = TcpListener::bind(addr).await?;
            server_loop_h2c(&tcp_listener, &shutdown_tx, &close_rx, app).await;
            // stop accepting new connections during shutdown periods
            drop(tcp_listener);
        }
        SocketAddr::Unix(addr) => {
            let Some(path) = addr.as_pathname() else {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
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
            let uds_listener = UnixListener::bind(path)?;
            server_loop_uds_h2c(&uds_listener, &shutdown_tx, &close_rx, app).await;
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
    if timeout(GRACEFUL_SHUTDOWN, close_tx.closed()).await.is_err() {
        log::warn!("failed to close all connections");
    }
    Ok(())
}

/// run the server loop, no tls, handle shudown.
pub async fn server_loop_h2c(
    tcp_listener: &TcpListener,
    shutdown_tx: &tokio::sync::watch::Sender<()>,
    close_rx: &tokio::sync::watch::Receiver<()>,
    app: &Router,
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
        tokio::spawn(handle_conn_h2c(app, TokioIo::new(conn), close_rx));
    }
}

/// run the server loop, no tls, handle shudown.
pub async fn server_loop_uds_h2c(
    unix_listener: &UnixListener,
    shutdown_tx: &tokio::sync::watch::Sender<()>,
    close_rx: &tokio::sync::watch::Receiver<()>,
    app: &Router,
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
        tokio::spawn(handle_conn_h2c(app, TokioIo::new(conn), close_rx));
    }
}

/// serve an incoming connection.
async fn handle_conn_h2c<I: hyper::rt::Read + hyper::rt::Write + Unpin + Send + 'static>(
    app: Router,
    stream: I,
    close_rx: tokio::sync::watch::Receiver<()>,
) {
    // Hyper also has its own `Service` trait and doesn't use tower. We can use
    // `hyper::service::service_fn` to create a hyper `Service` that calls our app through
    // `tower::Service::call`.
    let hyper_service = hyper::service::service_fn(move |request: Request<Incoming>| {
        // We have to clone `app` because hyper's `Service` uses `&self` whereas
        // tower's `Service` requires `&mut self`.
        // We don't need to call `poll_ready` since `Router` is always ready.
        let mut app = app.clone();
        app.as_service().call(request)
    });

    if let Err(err) = hyper_util::server::conn::auto::Builder::new(TokioExecutor::new())
        .http2()
        .serve_connection_with_upgrades(stream, hyper_service)
        .await
    {
        // skip tls UnexpectedEof:
        // https://docs.rs/rustls/latest/rustls/manual/_03_howto/index.html#unexpected-eof
        if !err
            .downcast_ref::<std::io::Error>()
            .is_some_and(|e| e.kind() == std::io::ErrorKind::UnexpectedEof)
        {
            log::debug!("error serving connection: {}", err)
        }
    }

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
async fn handle_accept_error(err: std::io::Error) {
    if !is_connection_error(&err) {
        log::error!("accept error: {err}");
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

#[inline]
fn is_connection_error(err: &std::io::Error) -> bool {
    matches!(
        err.kind(),
        std::io::ErrorKind::ConnectionRefused
            | std::io::ErrorKind::ConnectionAborted
            | std::io::ErrorKind::ConnectionReset
    )
}
