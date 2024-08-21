use auth::{RandBytes, SigninChallengeToken};
use axum::{
    extract::State,
    response::{IntoResponse, Response},
    Json,
};
use base64::{prelude::BASE64_STANDARD, Engine};
use hyper::{header::LOCATION, StatusCode};

use crate::{AppState, CONF, SIGNIN_PRIVATE_KEY};

/// internal API.
pub async fn credentials(
    State(state): State<AppState>,
    Json(code): Json<SigninChallengeToken>,
) -> impl IntoResponse {
    let Ok(code) = BASE64_STANDARD.decode(&code.ext.code) else {
        return StatusCode::UNAUTHORIZED;
    };
    let Ok(code): Result<RandBytes, _> = code.try_into() else {
        return StatusCode::UNAUTHORIZED;
    };
    if state.key_store.remove(&code).await {
        StatusCode::OK
    } else {
        StatusCode::UNAUTHORIZED
    }
}

pub(crate) async fn redirect_to_auth(state: &AppState, user_id: u64, url: &url::Url) -> Response {
    // generate sign in challenge token valid
    let (claims, code_bytes) = SigninChallengeToken::new(
        user_id,
        CONF.signin_challenge_valid_for,
        &mut *state.rng.lock().unwrap(),
    );
    let token = auth::encode_claims(&claims, &SIGNIN_PRIVATE_KEY).unwrap();

    // register challenge
    if !state
        .key_store
        .insert_ex(&code_bytes, CONF.signin_challenge_valid_for)
        .await
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    // redirect to auth service for the user to finish signin.
    let mut url = url.clone();
    url.query_pairs_mut().append_pair("code", &token);
    (StatusCode::FOUND, [(LOCATION, url.as_str())]).into_response()
}
