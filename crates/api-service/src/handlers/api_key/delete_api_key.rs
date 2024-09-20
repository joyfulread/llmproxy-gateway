use auth::RandBytes;
use axum::{
    extract::{Query, State},
    response::{IntoResponse as _, Response},
};
use endpoints::DB_DELETE_API_KEY;
use h2c_client::utils::AxumHttpClient as _;
use hyper::{Method, StatusCode};
use serde::Serialize;

use crate::{auth_middleware::UserId, AppState, API_KEY_SECRET};

use super::ApiKeyQuery;

#[derive(Serialize)]
pub struct DeleteApiKey {
    user_id: u32,
    api_key_id: RandBytes,
}

pub async fn delete_api_key(
    State(app): State<AppState>,
    UserId(user_id): UserId,
    Query(key): Query<ApiKeyQuery>,
) -> Response {
    let Some(full_key) = key.api_key else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    let Ok(api_key) = API_KEY_SECRET.verify(user_id, &full_key) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    app.db_client
        .request_json(
            Method::DELETE,
            &DB_DELETE_API_KEY,
            &DeleteApiKey {
                user_id,
                api_key_id: api_key.key,
            },
        )
        .await
}
