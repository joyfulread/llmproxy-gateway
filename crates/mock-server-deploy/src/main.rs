use axum::{
    extract::{Request, State},
    http::{header::AUTHORIZATION, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
// use axum_extra::{
//     headers::{authorization::Bearer, Authorization},
//     TypedHeader,
// };
use h2c_server::{run_server_h2c, ServerConfig};
use net_parse::SocketAddr;
use serde::Deserialize;
use std::{
    collections::HashMap,
    env::args,
    sync::{atomic::AtomicU64, Arc, Mutex},
};

struct AppState {
    request_count: AtomicU64,
    user_count: AtomicU64,
    mock_accounts: Mutex<HashMap<String, (String, u64)>>,
    passwords: Mutex<HashMap<u64, String>>,
}

impl AppState {
    fn inc(&self) -> u64 {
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
    });

    let app = axum::Router::new()
        .route("/", get(root))
        .nest(
            "/db",
            Router::new()
                .route("/email", post(db_email))
                .route("/signup", post(db_signup))
                .route("/signin", post(db_signin)),
        )
        .nest(
            "/user",
            Router::new()
                .route("/check_api_key", get(check_api_key))
                .route("/check_and_freeze_quota", post(check_and_freeze_quota))
                .route(
                    "/deduct_and_unfreeze_quota",
                    post(deduct_and_unfreeze_quota),
                ),
        )
        .with_state(state);

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("failed to start runtime");

    rt.block_on(run_server_h2c(&app, &addr, ServerConfig::default()))
}

async fn root(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    (StatusCode::OK, state.inc().to_string()).into_response()
}

/// GET 200 or 401
async fn check_api_key(req: Request) -> Response {
    // !!check bearer token
    // log::info!("token: ({})", token.token());
    // if token.token() == "congyutoken" {
    let token = req.headers().get(AUTHORIZATION);
    log::info!("token: {token:?}");
    if token.is_some_and(|header| header.as_bytes() == b"bearer congyutoken") {
        StatusCode::OK.into_response()
    } else {
        StatusCode::UNAUTHORIZED.into_response()
    }
}

#[derive(Deserialize, Debug)]
pub struct CreditCheck {
    pub model_id: String,
    pub input_token_estimate: usize,
}
/// POST
async fn check_and_freeze_quota(Json(credit_check): Json<CreditCheck>) -> Response {
    // !!check bearer token first
    println!("received credit check: {credit_check:?}");
    // Possible responses
    // 1. StatusCode::OK.into_response()
    // 2. StatusCode::UNAUTHORIZED.into_response();
    // 3. (StatusCode::TOO_MANY_REQUESTS, "insufficient_quota").into_response();
    // 4. (StatusCode::TOO_MANY_REQUESTS, "rate_limit_exceeded").into_response();
    // 5. StatusCode::INTERNAL_SERVER_ERROR.into_response() if other internal error
    (StatusCode::OK, 0u64.to_be_bytes()).into_response()
}

#[derive(Deserialize, Debug)]
pub struct CompletionUsage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
}
#[derive(Deserialize, Debug)]
pub struct DeductQuota {
    pub model_id: String,
    pub chat_id: u64,
    // if None, then we don't have usage info, force deduct frozen credit!
    pub usage: Option<CompletionUsage>,
}
/// POST
async fn deduct_and_unfreeze_quota(Json(deduct_quota): Json<DeductQuota>) -> Response {
    println!("received deduct quota: {deduct_quota:?}");
    // Possible responses
    // 1. StatusCode::OK.into_response()
    // 2. StatusCode::INTERNAL_SERVER_ERROR.into_response() if other internal error
    StatusCode::OK.into_response()
}

async fn db_signup(
    State(state): State<Arc<AppState>>,
    Json(account): Json<AccountBodyOwned>,
) -> impl IntoResponse {
    let (password, user_id) = match state.mock_accounts.lock().unwrap().entry(account.email) {
        std::collections::hash_map::Entry::Occupied(_) => {
            return (StatusCode::UNPROCESSABLE_ENTITY, "account exists").into_response();
        }
        std::collections::hash_map::Entry::Vacant(slot) => {
            // create account if not exist.
            let user_id = state
                .user_count
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            slot.insert((account.password.clone(), user_id));
            (account.password, user_id)
        }
    };

    // write to passwords vault
    state
        .passwords
        .lock()
        .unwrap()
        .insert(user_id, password.clone());

    (StatusCode::OK, user_id.to_be_bytes()).into_response()
}

async fn db_signin(
    State(state): State<Arc<AppState>>,
    Json(account): Json<AccountBodyOwned>,
) -> impl IntoResponse {
    let user_id = match state.mock_accounts.lock().unwrap().entry(account.email) {
        std::collections::hash_map::Entry::Occupied(info) => info.get().1,
        std::collections::hash_map::Entry::Vacant(_) => {
            return StatusCode::UNAUTHORIZED.into_response();
        }
    };

    if state
        .passwords
        .lock()
        .unwrap()
        .get(&user_id)
        .is_some_and(|pswd| pswd == &account.password)
    {
        (StatusCode::OK, user_id.to_be_bytes()).into_response()
    } else {
        StatusCode::UNAUTHORIZED.into_response()
    }
}

async fn db_email(State(state): State<Arc<AppState>>, email: String) -> impl IntoResponse {
    if state.mock_accounts.lock().unwrap().contains_key(&email) {
        StatusCode::OK.into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

#[derive(Deserialize)]
pub struct AccountBodyOwned {
    pub email: String,
    pub password: String,
}
