use std::str::FromStr as _;

use crate::{
    captcha::read_token_from_body, is_valid::is_valid_pswd, redirect::AccountInfo, AppState, CONF,
};
use axum::{
    extract::{self, State},
    response::{IntoResponse as _, Response},
};
use axum_extra::{
    headers::{authorization::Basic, Authorization},
    TypedHeader,
};
use email_service::lettre::Address;
use hyper::StatusCode;
use net_parse::LLMPROXY_GATEWAY_IP;

const SIGNIN_ACTION: &str = "signin";

/// public api, signin with email password
pub async fn signin_email_password(
    State(state): State<AppState>,
    TypedHeader(account): TypedHeader<Authorization<Basic>>,
    request: extract::Request,
) -> Response {
    let (parts, body) = request.into_parts();
    let remote_ip = parts
        .headers
        .get(LLMPROXY_GATEWAY_IP)
        .and_then(|h| h.to_str().ok());
    let Some(captcha_token) = read_token_from_body(body).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    // check password format.
    if let Err(e) = is_valid_pswd(account.password(), &CONF.password_config) {
        return (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()).into_response();
    }

    // check email format.
    if Address::from_str(account.username()).is_err() {
        return (StatusCode::UNPROCESSABLE_ENTITY, "invalid email address").into_response();
    };

    // check captcha.
    if !state
        .verify_captcha_token(
            &captcha_token,
            SIGNIN_ACTION,
            &CONF.captcha_expected_hostnames,
            remote_ip,
        )
        .await
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }

    state
        .post_email_password_to_db(
            &AccountInfo {
                email: account.username(),
                password: account.password(),
            },
            &CONF.db_query_email_password,
            &CONF.auth_signin,
        )
        .await
}
