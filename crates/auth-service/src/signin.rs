use std::str::FromStr as _;

use crate::{
    credentials::{post_email_password_to_db, AccountInfo},
    is_valid::is_valid_pswd,
    AppState, CONF,
};
use axum::{
    extract::State,
    response::{IntoResponse as _, Response},
};
use axum_extra::{
    headers::{authorization::Basic, Authorization},
    TypedHeader,
};
use email_service::lettre::Address;
use hyper::StatusCode;

/// public api, signin with email password
pub async fn signin_email_password(
    State(state): State<AppState>,
    TypedHeader(account): TypedHeader<Authorization<Basic>>,
) -> Response {
    // check password.
    if let Err(e) = is_valid_pswd(account.password(), &CONF.password_config) {
        return (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()).into_response();
    }

    // check email
    if Address::from_str(account.username()).is_err() {
        return (StatusCode::UNPROCESSABLE_ENTITY, "invalid email address").into_response();
    };

    post_email_password_to_db(
        &state,
        &AccountInfo {
            email: account.username(),
            password: account.password(),
        },
        CONF.db_query_email_password.clone(),
        &CONF.auth_signin,
    )
    .await
}
