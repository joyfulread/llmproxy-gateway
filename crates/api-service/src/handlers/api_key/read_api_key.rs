use axum::{
    body::Bytes,
    extract::{Query, State},
    response::{IntoResponse, Response},
};
use endpoints::{DB_GET_API_KEY_DETAILS, DB_LIST_API_KEY};
use h2c_client::utils::AxumHttpClient as _;
use hyper::{Method, StatusCode};

use crate::{auth_middleware::UserId, AppState, API_KEY_SECRET};

use super::ApiKeyQuery;

/// TODO: put rate limit on this.
pub async fn get_api_key(
    State(app): State<AppState>,
    UserId(user_id): UserId,
    Query(key): Query<ApiKeyQuery>,
) -> Response {
    if let Some(full_key) = key.api_key {
        // get single api key details
        let Ok(api_key) = API_KEY_SECRET.verify(user_id, &full_key) else {
            return StatusCode::UNAUTHORIZED.into_response();
        };
        app.db_client
            .request_bytes(
                Method::GET,
                &DB_GET_API_KEY_DETAILS,
                Bytes::copy_from_slice(&api_key.key),
            )
            .await
    } else {
        // list all api keys
        app.db_client
            .request_bytes(
                Method::GET,
                &DB_LIST_API_KEY,
                Bytes::copy_from_slice(&user_id.to_be_bytes()),
            )
            .await
    }
}
