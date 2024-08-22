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
use base64::{prelude::BASE64_STANDARD, Engine as _};
use futures::StreamExt as _;
use h2c_server::{run_server_h2c, ServerConfig};
use net_parse::SocketAddr;
use rand::{rngs::StdRng, SeedableRng};
use regex::Regex;
use serde::Deserialize;
use std::{
    collections::HashMap,
    env::args,
    fmt::Display,
    sync::{atomic::AtomicU64, Arc, LazyLock, Mutex},
    time::Duration,
};

static EMAIL_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9_.+-]+@[a-zA-Z0-9-]+\.[a-zA-Z0-9-.]+$").unwrap());

struct AppState {
    request_count: AtomicU64,
    user_count: AtomicU64,
    mock_accounts: Mutex<HashMap<String, (String, u64)>>,
    passwords: Mutex<HashMap<u64, String>>,
    mock_login_vaults: Mutex<HashMap<RandBytes, u64>>,
    rng: Mutex<StdRng>,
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
        mock_login_vaults: Default::default(),
        rng: Mutex::new(StdRng::from_entropy()),
    });

    let app = axum::Router::new()
        .route("/signup", post(signup))
        .route("/signin", post(signin))
        .route("/db/email", post(db_email))
        .route("/db/signup", post(db_signup))
        .route("/db/signin", post(db_signin))
        .route("/credentials", post(credentials))
        .route("/query", get(query))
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
        .route("/refresh", post(refresh))
        .route("/query_test", get(query_jwt_test))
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
        .nest(
            "/wildcard",
            Router::new()
                .route("/prioritized", get(wildcard_prioritized))
                .fallback(wildcard_others),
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

async fn api(State(state): State<Arc<AppState>>, req: Request) -> impl IntoResponse {
    let mut response = (StatusCode::OK, state.inc().to_string()).into_response();

    if let Some(auth) = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|header| header.to_str().ok())
    {
        response
            .headers_mut()
            .insert(AUTHORIZATION, HeaderValue::from_str(auth).unwrap());
    } else {
        response.headers_mut().remove(AUTHORIZATION);
    }
    response
}

async fn query(RawQuery(query): RawQuery) -> impl IntoResponse {
    if let Some(query) = query {
        (StatusCode::OK, query).into_response()
    } else {
        (StatusCode::OK, "").into_response()
    }
}

async fn refresh(req: Request) -> impl IntoResponse {
    let mut response = StatusCode::OK.into_response();

    if let Some(auth) = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|header| header.to_str().ok())
    {
        response
            .headers_mut()
            .insert(AUTHORIZATION, HeaderValue::from_str(auth).unwrap());
    } else {
        response.headers_mut().remove(AUTHORIZATION);
    }
    response
}

async fn query_jwt_test(RawQuery(query): RawQuery, req: Request) -> impl IntoResponse {
    let mut response = (StatusCode::OK, query.unwrap_or_default()).into_response();

    if let Some(auth) = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|header| header.to_str().ok())
    {
        response
            .headers_mut()
            .insert(AUTHORIZATION, HeaderValue::from_str(auth).unwrap());
    } else {
        response.headers_mut().remove(AUTHORIZATION);
    }
    response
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

static AUTH_SIGNIN: LazyLock<url::Url> =
    LazyLock::new(|| url::Url::try_from("https://auth.example.com:8443/signin").unwrap());
static SIGNIN_PRIVATE_KEY: LazyLock<auth::EncodingKey> =
    LazyLock::new(|| auth::load_encoding_key("./keys/eddsa_mock-auth_private.pem").unwrap());
const SIGNIN_CHALLENGE_VALID_FOR: u64 = 10;

/// GET 200 or 401
async fn check_api_key() -> Response {
    // !!check bearer token
    StatusCode::OK.into_response()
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

fn redirect_to_auth(user_id: u64, state: Arc<AppState>, url: &url::Url) -> Response {
    // generate sign in challenge token valid
    let (claims, code_bytes) = SigninChallengeToken::new(
        user_id,
        SIGNIN_CHALLENGE_VALID_FOR,
        &mut *state.rng.lock().unwrap(),
    );
    let token = auth::encode_claims(&claims, &SIGNIN_PRIVATE_KEY).unwrap();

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
    let mut url = url.clone();
    url.query_pairs_mut().append_pair("code", &token);
    (StatusCode::SEE_OTHER, [(LOCATION, url.as_str())]).into_response()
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

async fn signup(
    State(state): State<Arc<AppState>>,
    Json(account): Json<AccountBodyOwned>,
) -> impl IntoResponse {
    if !is_valid_email(&account.email) {
        return (StatusCode::UNPROCESSABLE_ENTITY, "invalid email").into_response();
    }

    if let Err(e) = is_valid_pswd(&account.password) {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("invalid password: {e}"),
        )
            .into_response();
    }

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

    redirect_to_auth(user_id, state, &AUTH_SIGNIN)
}

async fn signin(
    State(state): State<Arc<AppState>>,
    Json(account): Json<AccountBodyOwned>,
) -> impl IntoResponse {
    let user_id = match state.mock_accounts.lock().unwrap().entry(account.email) {
        std::collections::hash_map::Entry::Occupied(info) => info.get().1,
        std::collections::hash_map::Entry::Vacant(_) => {
            return StatusCode::UNAUTHORIZED.into_response();
        }
    };

    redirect_to_auth(user_id, state, &AUTH_SIGNIN)
}

/// internal api service
async fn credentials(
    State(state): State<Arc<AppState>>,
    Json(challenge): Json<auth::SigninChallengeToken>,
) -> impl IntoResponse {
    let Ok(code_bytes) = BASE64_STANDARD.decode(&challenge.ext.code) else {
        return StatusCode::UNAUTHORIZED;
    };
    let Ok(code_bytes): Result<RandBytes, _> = code_bytes.try_into() else {
        return StatusCode::UNAUTHORIZED;
    };
    let Some(user_id) = state.mock_login_vaults.lock().unwrap().remove(&code_bytes) else {
        return StatusCode::UNAUTHORIZED;
    };
    if user_id == challenge.sub {
        StatusCode::OK
    } else {
        StatusCode::UNAUTHORIZED
    }
}

fn is_valid_email(email: &str) -> bool {
    // Check if the email matches the regex
    EMAIL_REGEX.is_match(email)
}

#[derive(Deserialize)]
pub struct AccountBodyOwned {
    pub email: String,
    pub password: String,
}

enum PasswordError {
    InvalidLength,
    MissingUppercase,
    MissingLowercase,
    MissingDigit,
    MissingSpecial,
    IllegalCharacter,
}

impl Display for PasswordError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PasswordError::InvalidLength => {
                write!(f, "Password must be between 8 and 64 characters")
            }
            PasswordError::MissingUppercase => {
                write!(f, "Password must contain at least one uppercase letter")
            }
            PasswordError::MissingLowercase => {
                write!(f, "Password must contain at least one lowercase letter")
            }
            PasswordError::MissingDigit => write!(f, "Password must contain at least one digit"),
            PasswordError::MissingSpecial => {
                write!(f, "Password must contain at least one special character")
            }
            PasswordError::IllegalCharacter => write!(f, "Password contains illegal characters"),
        }
    }
}

/// at least one uppercase letter
/// at least one lowercase letter
/// at least one digit
/// at least one special character "!@#$%^&*()-_+=~`[]{}|;:,.<>?"
/// at most 64 characters
/// at least 8 characters
/// no whitespace or other illegal characters
fn is_valid_pswd(password: &str) -> Result<(), PasswordError> {
    // length between 8 and 64
    if password.len() < 8 || password.len() > 64 {
        return Err(PasswordError::InvalidLength);
    }
    const SPECIAL_CHARS: &str = "!@#$%^&*()-_+=~`[]<>{}|;:,.<>?'/";
    let mut has_upper = false;
    let mut has_lower = false;
    let mut has_digit = false;
    let mut has_special = false;
    for c in password.chars() {
        if c.is_ascii_uppercase() {
            has_upper = true;
        } else if c.is_ascii_lowercase() {
            has_lower = true;
        } else if c.is_ascii_digit() {
            has_digit = true;
        } else if SPECIAL_CHARS.contains(c) {
            has_special = true;
        } else {
            // invalid character
            return Err(PasswordError::IllegalCharacter);
        }
    }
    if !has_upper {
        return Err(PasswordError::MissingUppercase);
    }
    if !has_lower {
        return Err(PasswordError::MissingLowercase);
    }
    if !has_digit {
        return Err(PasswordError::MissingDigit);
    }
    if !has_special {
        return Err(PasswordError::MissingSpecial);
    }
    Ok(())
}
