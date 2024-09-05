use auth::{
    redis::{refresh_redis_key, signin_redis_key},
    RandBytes, RefreshToken, SigninChallengeToken,
};
use axum::{
    extract::{Request, State},
    response::{IntoResponse, Response},
};
use base64::{prelude::BASE64_STANDARD, Engine as _};
use hyper::{
    header::{AUTHORIZATION, SET_COOKIE},
    StatusCode,
};

use crate::{
    app::AuthApp,
    tokens::{new_access_token, set_cookie_refresh_token, DELETE_COOKIE_REFRESH_TOKEN},
    CONF,
};

pub async fn signin(State(app): State<AuthApp>, req: Request) -> impl IntoResponse {
    // Check that the signin code exists in redis.
    let Some(code) = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|payload| auth::decode_payload::<SigninChallengeToken>(payload).ok())
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(signin_code) = BASE64_STANDARD.decode(&code.ext.code) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(signin_code): Result<RandBytes, _> = signin_code.try_into() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !app.key_store.del(&signin_redis_key(signin_code)).await {
        return StatusCode::UNAUTHORIZED.into_response();
    }

    // Generate signin tokens.
    let Some(refresh_token) = app.new_refresh_token(code.sub).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let access_token = match new_access_token(code.sub) {
        Err(e) => {
            log::error!("error generating new access token {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        Ok(token) => token,
    };

    let Ok(response) = Response::builder()
        .status(StatusCode::OK)
        .header(
            SET_COOKIE,
            set_cookie_refresh_token(&refresh_token, &CONF.cookie_domain).to_string(),
        )
        .body(access_token.into())
    else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    response
}

pub async fn signout(State(app): State<AuthApp>, req: Request) -> impl IntoResponse {
    // Extract jti from refresh token.
    let Some(refresh_token) = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|payload| auth::decode_payload::<RefreshToken>(payload).ok())
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(jti_bytes) = BASE64_STANDARD.decode(refresh_token.ext.jti.as_bytes()) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(jti_bytes): Result<RandBytes, _> = jti_bytes.try_into() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    // Remove refresh token.
    if !app
        .key_store
        .zrem(&refresh_redis_key(refresh_token.sub), &jti_bytes)
        .await
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }

    let Ok(response) = Response::builder()
        .status(StatusCode::NO_CONTENT)
        .header(SET_COOKIE, DELETE_COOKIE_REFRESH_TOKEN.as_str())
        .body(().into())
    else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    response
}

pub async fn refresh(State(app): State<AuthApp>, req: Request) -> impl IntoResponse {
    // Extract jti from refresh token.
    let Some(refresh_token) = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|payload| auth::decode_payload::<RefreshToken>(payload).ok())
    else {
        log::error!("error decoding refresh token (should NEVER happen)");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Ok(jti_bytes) = BASE64_STANDARD.decode(refresh_token.ext.jti.as_bytes()) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(jti_bytes): Result<RandBytes, _> = jti_bytes.try_into() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    if app
        .key_store
        .zscore(&refresh_redis_key(refresh_token.sub), &jti_bytes)
        .await
        .is_none()
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }

    let access_token = match new_access_token(refresh_token.sub) {
        Err(e) => {
            log::error!("error generating new access token {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        Ok(token) => token,
    };

    (StatusCode::OK, access_token).into_response()
}
