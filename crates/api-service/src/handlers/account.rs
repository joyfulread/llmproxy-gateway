use axum::{body::Bytes, extract::State, response::Response};
use endpoints::DB_GET_ACCOUNT;
use hyper::Method;

use crate::{auth_middleware::UserId, utils::make_db_request_bytes, AppState};

pub async fn get_account_info(State(app): State<AppState>, UserId(user_id): UserId) -> Response {
    make_db_request_bytes(
        &app,
        Method::GET,
        &DB_GET_ACCOUNT,
        Bytes::copy_from_slice(&user_id.to_be_bytes()),
    )
    .await
}
