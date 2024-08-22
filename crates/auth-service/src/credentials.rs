use auth::{RandBytes, SigninChallengeToken};
use axum::{
    extract::State,
    http::HeaderValue,
    response::{IntoResponse, Response},
    Json,
};
use base64::{prelude::BASE64_STANDARD, Engine};
use http_body_util::BodyExt as _;
use hyper::{
    body::Buf as _,
    header::{CONTENT_TYPE, LOCATION},
    Method, Request, StatusCode, Uri, Version,
};
use keystore::make_key;
use mime::APPLICATION_JSON;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::{AppState, CONF, SIGNIN_PRIVATE_KEY};

const SIGNIN_PREFIX: &[u8] = b"signin:";

#[derive(Deserialize, Serialize)]
pub struct AccountInfo {
    pub email: String,
    pub password: String,
}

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
    if state.key_store.del(make_key(SIGNIN_PREFIX, &code)).await {
        StatusCode::OK
    } else {
        StatusCode::UNAUTHORIZED
    }
}

/// Post email password to db, and get user id, and redirect user to
/// auth server.
pub async fn post_email_password_to_db(
    state: &AppState,
    account: &AccountInfo,
    db_uri: Uri,
    redirect_url: &Url,
) -> Response {
    let Ok(account) = serde_json::to_string(account) else {
        log::error!("Error Json serializing AccountBodyOwned");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let req = match Request::builder()
        .version(Version::HTTP_2)
        .method(Method::POST)
        .uri(db_uri)
        .header(
            CONTENT_TYPE,
            HeaderValue::from_static(APPLICATION_JSON.as_ref()),
        )
        .body(account.into())
    {
        Ok(req) => req,
        Err(e) => {
            log::error!("error building request to post account info to db: {}", e);
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    let rsp = match state.db_client.request(req).await {
        Ok(rsp) => rsp,
        Err(e) => {
            log::error!("error making POST request of account info to db: {}", e);
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    if rsp.status().is_success() {
        let Ok(collected) = rsp.into_body().collect().await else {
            log::error!("error reading userid after posting account info to db");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let mut rsp = collected.aggregate();
        if rsp.remaining() != 8 {
            log::error!("error reading userid after posting account info to db (not 8 bytes)");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        let user_id = rsp.get_u64();
        redirect_to_auth(state, user_id, redirect_url).await
    } else {
        rsp.into_response()
    }
}

pub(crate) async fn redirect_to_auth(state: &AppState, user_id: u64, url: &url::Url) -> Response {
    // generate sign in challenge token valid
    let (claims, code) = SigninChallengeToken::new(
        user_id,
        CONF.signin_challenge_valid_for,
        &mut *state.rng.lock().unwrap(),
    );
    let token = auth::encode_claims(&claims, &SIGNIN_PRIVATE_KEY).unwrap();

    // register challenge
    if !state
        .key_store
        .set_ex(
            make_key(SIGNIN_PREFIX, &code),
            CONF.signin_challenge_valid_for,
        )
        .await
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    // redirect to auth service for the user to finish signin.
    let mut url = url.clone();
    url.query_pairs_mut().append_pair("code", &token);
    (StatusCode::FOUND, [(LOCATION, url.as_str())]).into_response()
}
