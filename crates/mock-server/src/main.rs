mod handlers;

use auth::RandBytes;
use axum::{
    routing::{get, post},
    Router,
};
use h2c_server::{run_server_h2c, ServerConfig};
use net_parse::SocketAddr;
use std::{
    collections::HashMap,
    env::args,
    sync::{atomic::AtomicU32, Arc, Mutex},
};

use handlers::*;

pub struct AppState {
    request_count: AtomicU32,
    user_count: AtomicU32,
    mock_accounts: Mutex<HashMap<String, (String, u32)>>,
    passwords: Mutex<HashMap<u32, String>>,
    mock_login_vaults: Mutex<HashMap<RandBytes, u32>>,
}

impl AppState {
    fn inc(&self) -> u32 {
        self.request_count
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    }
}

fn main() -> std::io::Result<()> {
    env_logger::init();
    // pass address
    let args = args().collect::<Vec<_>>();
    if args.len() != 2 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("Usage: {} <address>", args[0]),
        ));
    }

    let addr = SocketAddr::try_from(args[1].as_str())
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;

    let state = Arc::new(AppState {
        request_count: Default::default(),
        user_count: Default::default(),
        mock_accounts: Default::default(),
        passwords: Default::default(),
        mock_login_vaults: Default::default(),
    });

    let app = axum::Router::new()
        .route("/signup", post(signup))
        .route("/signin", post(signin))
        .route("/query", get(just_return_query))
        .route("/drain", post(drain))
        .route("/one_byte", post(one_byte))
        .route(
            "/",
            get(root)
                .post(root)
                .put(api)
                .patch(root)
                .trace(root)
                .delete(root),
        )
        .route(
            "/api",
            get(api)
                .post(api)
                .put(api)
                .patch(api)
                .trace(api)
                .delete(api),
        )
        .route("/refresh", post(just_return_auth_header))
        .route("/query_test", get(query_jwt_test))
        .nest(
            "/wildcard",
            Router::new()
                .route("/prioritized", get(wildcard_prioritized))
                .fallback(wildcard_others),
        )
        .with_state(state);

    let rt = tokio::init_runtime(0).expect("failed to start runtime");

    rt.block_on(run_server_h2c(&app, &addr, ServerConfig::default()))
}
