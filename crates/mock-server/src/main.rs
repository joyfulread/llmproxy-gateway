use auth::{RandBytes, SigninChallengeToken};
use axum::{
    extract::{RawQuery, Request, State},
    http::{
        header::{AUTHORIZATION, LOCATION},
        HeaderValue, StatusCode,
    },
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use futures::StreamExt as _;
use h2c_server::{run_server_h2c, ServerConfig};
use net_parse::SocketAddr;
use serde::Deserialize;
use std::{
    collections::HashMap,
    env::args,
    sync::{atomic::AtomicU32, Arc, LazyLock, Mutex},
    time::Duration,
};

struct AppState {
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

async fn root(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    (StatusCode::OK, state.inc().to_string()).into_response()
}

async fn api(State(state): State<Arc<AppState>>, req: Request) -> impl IntoResponse {
    let mut response = (StatusCode::OK, state.inc().to_string()).into_response();
    insert_req_auth_into_rsp(&req, &mut response);
    response
}

async fn just_return_query(RawQuery(query): RawQuery) -> impl IntoResponse {
    if let Some(query) = query {
        (StatusCode::OK, query).into_response()
    } else {
        (StatusCode::OK, "").into_response()
    }
}

async fn just_return_auth_header(req: Request) -> impl IntoResponse {
    let mut response = StatusCode::OK.into_response();
    insert_req_auth_into_rsp(&req, &mut response);
    response
}

async fn query_jwt_test(RawQuery(query): RawQuery, req: Request) -> impl IntoResponse {
    let mut response = (StatusCode::OK, query.unwrap_or_default()).into_response();
    insert_req_auth_into_rsp(&req, &mut response);
    response
}

fn insert_req_auth_into_rsp(req: &Request, rsp: &mut Response) {
    if let Some(auth) = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|header| header.to_str().ok())
    {
        rsp.headers_mut()
            .insert(AUTHORIZATION, HeaderValue::from_str(auth).unwrap());
    } else {
        rsp.headers_mut().remove(AUTHORIZATION);
    }
}

async fn drain(req: Request) -> impl IntoResponse {
    const LIMIT: usize = 1024 * 1024 * 1024;
    let mut received: usize = 0;
    let mut stream = req.into_body().into_data_stream();
    while let Some(data) = stream.next().await {
        received += data.unwrap().len();
        if received > LIMIT {
            // to differentiate from gateway's PAYLOAD_TOO_LARGE error.
            return StatusCode::BAD_REQUEST;
        }
    }
    StatusCode::OK
}

async fn one_byte(req: Request) -> impl IntoResponse {
    const LIMIT: usize = 0;
    let mut received: usize = 0;
    let mut stream = req.into_body().into_data_stream();
    while let Some(data) = stream.next().await {
        received += data.unwrap().len();
        if received > LIMIT {
            // to differentiate from gateway's PAYLOAD_TOO_LARGE error.
            return StatusCode::BAD_REQUEST;
        }
    }
    StatusCode::OK
}

/// /wildcard/prioritized
async fn wildcard_prioritized() -> impl IntoResponse {
    (StatusCode::OK, "wildcard_prioritized").into_response()
}

async fn wildcard_others(req: Request) -> impl IntoResponse {
    (StatusCode::OK, req.uri().path().to_string()).into_response()
}

static AUTH_SIGNIN: &str = "https://www.example.com:8443/auth/signin";
static AUTH_PRIVATE_KEY: LazyLock<auth::EncodingKey> =
    LazyLock::new(|| auth::load_encoding_key("./keys/eddsa_mock-auth_private.pem").unwrap());
const SIGNIN_CHALLENGE_VALID_FOR: u64 = 10;

fn redirect_to_auth(user_id: u32, state: Arc<AppState>, url: &str) -> Response {
    // generate sign in challenge token valid
    let (claims, code_bytes) =
        SigninChallengeToken::new(user_id, SIGNIN_CHALLENGE_VALID_FOR, &mut rand::thread_rng());
    let token = auth::encode_claims(&claims, &AUTH_PRIVATE_KEY).unwrap();

    // register challenge
    state
        .mock_login_vaults
        .lock()
        .unwrap()
        .insert(code_bytes, user_id);

    // register a task that removes the challenge soon
    let state_clone = state.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(SIGNIN_CHALLENGE_VALID_FOR)).await;
        state_clone
            .mock_login_vaults
            .lock()
            .unwrap()
            .remove(&code_bytes)
    });

    // redirect to auth service for the user to finish signin.
    (
        StatusCode::SEE_OTHER,
        [(LOCATION, format!("{url}?code={token}"))],
    )
        .into_response()
}

async fn signup(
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

    redirect_to_auth(user_id, state, AUTH_SIGNIN)
}

async fn signin(
    State(state): State<Arc<AppState>>,
    Json(account): Json<AccountBodyOwned>,
) -> impl IntoResponse {
    let Some(user_id) = state
        .mock_accounts
        .lock()
        .unwrap()
        .get(&account.email)
        .map(|(_, user_id)| *user_id)
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    redirect_to_auth(user_id, state, AUTH_SIGNIN)
}

#[derive(Deserialize)]
pub struct AccountBodyOwned {
    pub email: String,
    pub password: String,
}
