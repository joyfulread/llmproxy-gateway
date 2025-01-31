use auth::api_key::ApiKeyInfo;
use axum::{
    body::Bytes,
    extract::{Query, State},
    response::{IntoResponse, Response},
};
use endpoints::{DB_GET_API_KEY_DETAILS, DB_LIST_API_KEY};
use h2c_client::utils::AxumHttpClient as _;
use hyper::{Method, StatusCode};

use crate::{auth_middleware::UserId, AppState, API_KEY_SECRET};

// queries

use super::ApiKeyQuery;

// handlers

pub async fn get_api_key(
    State(app): State<AppState>,
    UserId(user_id): UserId,
    Query(key): Query<ApiKeyQuery>,
) -> Response {
    if let Some(full_key) = key.api_key {
        // ensure that the api key belongs to this user
        let Ok(api_key) = API_KEY_SECRET.verify(user_id, &full_key) else {
            return StatusCode::UNAUTHORIZED.into_response();
        };
        get_single_api_key_details(&app, &api_key).await
    } else {
        list_all_api_keys(&app, user_id).await
    }
}

// utils

async fn get_single_api_key_details(app: &AppState, api_key: &ApiKeyInfo) -> Response {
    app.db_client
        .request_bytes(
            Method::GET,
            &DB_GET_API_KEY_DETAILS,
            Bytes::copy_from_slice(&api_key.key),
        )
        .await
}

async fn list_all_api_keys(app: &AppState, user_id: u32) -> Response {
    app.db_client
        .request_bytes(
            Method::GET,
            &DB_LIST_API_KEY,
            Bytes::copy_from_slice(&user_id.to_be_bytes()),
        )
        .await
}
