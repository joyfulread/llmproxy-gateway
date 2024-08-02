use axum::{
    extract::State,
    http::{header::AUTHORIZATION, HeaderMap, HeaderValue},
    response::IntoResponse,
    routing::get,
    Router,
};
use gateway::SocketAddrConfig;
use hyper::StatusCode;
use std::{
    env::args,
    sync::{atomic::AtomicU64, Arc},
};
use tokio::net::TcpListener;

#[cfg(feature = "uds")]
mod unix {
    pub use axum::extract::connect_info;
    pub use axum::http::Request;
    pub use hyper::body::Incoming;
    pub use hyper_util::{
        rt::{TokioExecutor, TokioIo},
        server,
    };
    pub use std::convert::Infallible;
    use std::sync::Arc;
    pub use tokio::net::{unix::UCred, UnixListener, UnixStream};
    pub use tower::Service;

    #[derive(Clone, Debug)]
    #[allow(dead_code)]
    pub struct UdsConnectInfo {
        peer_addr: Arc<tokio::net::unix::SocketAddr>,
        peer_cred: UCred,
    }

    impl connect_info::Connected<&UnixStream> for UdsConnectInfo {
        fn connect_info(target: &UnixStream) -> Self {
            let peer_addr = target.peer_addr().unwrap();
            let peer_cred = target.peer_cred().unwrap();

            Self {
                peer_addr: Arc::new(peer_addr),
                peer_cred,
            }
        }
    }

    pub fn unwrap_infallible<T>(result: Result<T, Infallible>) -> T {
        match result {
            Ok(value) => value,
            Err(err) => match err {},
        }
    }
}
#[cfg(feature = "uds")]
use unix::*;

#[derive(Default, Clone)]
struct AppState {
    request_count: Arc<AtomicU64>,
}

impl AppState {
    fn inc(&self) {
        self.request_count
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

#[tokio::main]
async fn main() -> Result<(), String> {
    // pass address
    let args = args().collect::<Vec<_>>();
    if args.len() != 2 {
        return Err(format!("Usage: {} <address>", args[0]));
    }

    let sock = SocketAddrConfig::try_from(args[1].as_str())?;

    let app = Router::new()
        .route(
            "/",
            get(handler_root)
                .post(handler_root)
                .put(handler_root)
                .patch(handler_root)
                .delete(handler_root)
                .trace(handler_root),
        )
        .route(
            "/api",
            get(handler_api)
                .post(handler_api)
                .put(handler_api)
                .patch(handler_api)
                .delete(handler_api)
                .trace(handler_api),
        )
        .route("/_health", get(handler_health))
        .with_state(AppState::default());

    match sock.0 {
        gateway::SocketAddr::Inet(addr) => {
            let listener = TcpListener::bind(addr)
                .await
                .map_err(|e| format!("Error binding to {addr}: {e}"))?;
            axum::serve(listener, app).await.ok();
        }
        #[cfg(feature = "uds")]
        gateway::SocketAddr::Unix(addr) => {
            let pathname = addr.as_pathname().unwrap();
            let _ = tokio::fs::remove_file(&pathname).await;
            tokio::fs::create_dir_all(pathname.parent().unwrap())
                .await
                .unwrap();
            let listener = UnixListener::bind(pathname)
                .map_err(|e| format!("Error binding to unix socket: {e}"))?;
            let mut make_service = app.into_make_service_with_connect_info::<UdsConnectInfo>();

            loop {
                let (socket, _remote_addr) = listener.accept().await.unwrap();

                let tower_service = unwrap_infallible(make_service.call(&socket).await);

                tokio::spawn(async move {
                    let socket = TokioIo::new(socket);

                    let hyper_service =
                        hyper::service::service_fn(move |request: Request<Incoming>| {
                            tower_service.clone().call(request)
                        });

                    if let Err(err) = server::conn::auto::Builder::new(TokioExecutor::new())
                        .serve_connection_with_upgrades(socket, hyper_service)
                        .await
                    {
                        eprintln!("failed to serve connection: {err:#}");
                    }
                });
            }
        }
        #[cfg(not(feature = "uds"))]
        gateway::SocketAddr::Unix(_) => return Err("unix socket only works on unix".into()),
    }

    Ok(())
}

async fn handler_root(State(state): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    state.inc();

    let auth_header = headers
        .get(AUTHORIZATION)
        .and_then(|header| header.to_str().ok());

    let mut response = "hello world".into_response();
    if let Some(auth) = auth_header {
        response
            .headers_mut()
            .insert(AUTHORIZATION, HeaderValue::from_str(auth).unwrap());
    } else {
        response.headers_mut().remove(AUTHORIZATION);
    }
    response
}

async fn handler_api(State(state): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    state.inc();

    let auth_header = headers
        .get(AUTHORIZATION)
        .and_then(|header| header.to_str().ok());

    let mut response = "hello world".into_response();
    if let Some(auth) = auth_header {
        response
            .headers_mut()
            .insert(AUTHORIZATION, HeaderValue::from_str(auth).unwrap());
    } else {
        response.headers_mut().remove(AUTHORIZATION);
    }
    response
}

async fn handler_health() -> impl IntoResponse {
    StatusCode::OK
}
