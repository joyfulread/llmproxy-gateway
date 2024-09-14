use axum::{extract::State, http::HeaderValue};
use endpoints::DB_CREATE_API_KEY;
use hyper::{header::CONTENT_TYPE, Method, Request};

use crate::{auth_middleware::UserId, AppState};

async fn create_api_key(State(app): State<AppState>, UserId(user_id): UserId) {
    Request::builder()
        .uri(&*DB_CREATE_API_KEY)
        .method(Method::POST)
        .header(
            CONTENT_TYPE,
            HeaderValue::from_static(mime::APPLICATION_JSON.as_ref()),
        );
}
