use auth::{RandBytes, SigninChallengeToken};
use axum::{
    extract::{RawQuery, Request, State},
    http::{
        header::{AUTHORIZATION, LOCATION},
        HeaderValue, StatusCode,
    },
    response::{IntoResponse, Response},
    Json,
};
use futures::StreamExt as _;
use serde::Deserialize;
use std::{
    sync::{Arc, LazyLock},
    time::Duration,
};

use crate::AppState;

pub async fn root(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    (StatusCode::OK, state.inc().to_string()).into_response()
}

pub async fn api(State(state): State<Arc<AppState>>, req: Request) -> impl IntoResponse {
    let mut response = (StatusCode::OK, state.inc().to_string()).into_response();
    insert_req_auth_into_rsp(&req, &mut response);
    response
}

pub async fn just_return_query(RawQuery(query): RawQuery) -> impl IntoResponse {
    if let Some(query) = query {
        (StatusCode::OK, query).into_response()
    } else {
        (StatusCode::OK, "").into_response()
    }
}

pub async fn just_return_auth_header(req: Request) -> impl IntoResponse {
    let mut response = StatusCode::OK.into_response();
    insert_req_auth_into_rsp(&req, &mut response);
    response
}

pub async fn query_jwt_test(RawQuery(query): RawQuery, req: Request) -> impl IntoResponse {
    let mut response = (StatusCode::OK, query.unwrap_or_default()).into_response();
    insert_req_auth_into_rsp(&req, &mut response);
    response
}

pub async fn drain(req: Request) -> impl IntoResponse {
    const LIMIT: usize = 1024 * 1024 * 1024;
    drain_at_most(req, LIMIT).await
}

pub async fn one_byte(req: Request) -> impl IntoResponse {
    const LIMIT: usize = 0;
    drain_at_most(req, LIMIT).await
}

pub async fn wildcard_prioritized() -> impl IntoResponse {
    (StatusCode::OK, "wildcard_prioritized").into_response()
}

pub async fn wildcard_others(req: Request) -> impl IntoResponse {
    (StatusCode::OK, req.uri().path().to_string()).into_response()
}

pub fn redirect_to_auth(user_id: u32, state: Arc<AppState>, url: &str) -> Response {
    let (claims, code_bytes) =
        SigninChallengeToken::new(user_id, SIGNIN_CHALLENGE_VALID_FOR, &mut rand::thread_rng());
    let token = auth::encode_claims(&claims, &AUTH_PRIVATE_KEY).unwrap();

    register_challenge(&state, code_bytes, user_id);
    spawn_timeout_remove_challenge(&state, code_bytes);

    (
        StatusCode::SEE_OTHER,
        [(LOCATION, format!("{url}?code={token}"))],
    )
        .into_response()
}

pub async fn signup(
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

pub async fn signin(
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

// utils

#[derive(Deserialize)]
pub struct AccountBodyOwned {
    pub email: String,
    pub password: String,
}

static AUTH_SIGNIN: &str = "https://www.example.com:8443/auth/signin";
static AUTH_PRIVATE_KEY: LazyLock<auth::EncodingKey> =
    LazyLock::new(|| auth::load_encoding_key("./keys/eddsa_mock-auth_private.pem").unwrap());
const SIGNIN_CHALLENGE_VALID_FOR: u64 = 10;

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

async fn drain_at_most(req: Request, limit: usize) -> impl IntoResponse {
    let mut received: usize = 0;
    let mut stream = req.into_body().into_data_stream();
    while let Some(data) = stream.next().await {
        received += data.unwrap().len();
        if received > limit {
            // to differentiate from gateway's PAYLOAD_TOO_LARGE error.
            return StatusCode::BAD_REQUEST;
        }
    }
    StatusCode::OK
}

fn register_challenge(state: &AppState, code_bytes: RandBytes, user_id: u32) {
    // register challenge
    state
        .mock_login_vaults
        .lock()
        .unwrap()
        .insert(code_bytes, user_id);
}

fn spawn_timeout_remove_challenge(state: &Arc<AppState>, code_bytes: RandBytes) {
    let state_clone = state.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(SIGNIN_CHALLENGE_VALID_FOR)).await;
        state_clone
            .mock_login_vaults
            .lock()
            .unwrap()
            .remove(&code_bytes)
    });
}
