use auth::{RandBytes, RefreshToken, SigninChallengeToken, Token};
use axum::{
    extract::{Request, State},
    response::{IntoResponse, Response},
};
use base64::{prelude::BASE64_STANDARD, Engine as _};
use h2c_server::OK;
use hyper::{
    header::{AUTHORIZATION, SET_COOKIE},
    StatusCode,
};
use serde::de::DeserializeOwned;

use crate::{
    app::AuthApp,
    tokens::{set_cookie_refresh_token, DELETE_COOKIE_REFRESH_TOKEN},
    CONF,
};

// handlers

pub async fn signin(State(app): State<AuthApp>, req: Request) -> impl IntoResponse {
    let (code, signin_code) = OK!(extract::<SigninChallengeToken>(&req));
    OK!(app.check_signin_code_exists(&signin_code).await);
    let refresh_token = OK!(app.gen_refresh_token(code.sub).await);
    let access_token = OK!(AuthApp::gen_access_token(code.sub));
    signin_response(refresh_token, access_token)
}

pub async fn signout(State(app): State<AuthApp>, req: Request) -> impl IntoResponse {
    let (refresh_token, jti_bytes) = OK!(extract::<RefreshToken>(&req));
    OK!(app
        .check_refresh_token_and_remove(refresh_token.sub, &jti_bytes)
        .await);
    signout_response()
}

pub async fn refresh(State(app): State<AuthApp>, req: Request) -> impl IntoResponse {
    let (refresh_token, jti_bytes) = OK!(extract::<RefreshToken>(&req));
    OK!(app
        .check_refresh_token_exists(refresh_token.sub, &jti_bytes)
        .await);
    let access_token = OK!(AuthApp::gen_access_token(refresh_token.sub));
    (StatusCode::OK, access_token).into_response()
}

// responses

fn signin_response(refresh_token: String, access_token: String) -> Response {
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

fn signout_response() -> Response {
    let Ok(response) = Response::builder()
        .status(StatusCode::NO_CONTENT)
        .header(SET_COOKIE, DELETE_COOKIE_REFRESH_TOKEN.as_str())
        .body(().into())
    else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    response
}

// extractors

fn get_authorization_header<T: DeserializeOwned>(req: &Request) -> Result<T, Response> {
    let Some(code) = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|payload| auth::decode_payload::<T>(payload).ok())
    else {
        return Err(StatusCode::UNAUTHORIZED.into_response());
    };
    Ok(code)
}

fn decode_hex_code(hex_bytes: &[u8]) -> Result<RandBytes, Response> {
    let Ok(code) = BASE64_STANDARD.decode(hex_bytes) else {
        return Err(StatusCode::UNAUTHORIZED.into_response());
    };
    let Ok(code): Result<RandBytes, _> = code.try_into() else {
        return Err(StatusCode::UNAUTHORIZED.into_response());
    };
    Ok(code)
}

fn extract<T: DeserializeOwned + Token>(req: &Request) -> Result<(T, RandBytes), Response> {
    let auth_token = get_authorization_header::<T>(req)?;
    let code = decode_hex_code(auth_token.code_bytes())?;
    Ok((auth_token, code))
}
