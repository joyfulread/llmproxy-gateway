use axum::{body::Bytes, extract::State, response::Response};
use endpoints::DB_GET_ACCOUNT;
use h2c_client::utils::AxumHttpClient as _;
use hyper::Method;

use crate::{auth_middleware::UserId, AppState};

// handlers

pub async fn get_account_info(State(app): State<AppState>, UserId(user_id): UserId) -> Response {
    app.db_client
        .request_bytes(
            Method::GET,
            &DB_GET_ACCOUNT,
            Bytes::copy_from_slice(&user_id.to_be_bytes()),
        )
        .await
}
