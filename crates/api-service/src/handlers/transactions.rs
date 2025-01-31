use auth::{api_key::ApiKeyInfo, RandBytes};
use axum::{
    body::Bytes,
    extract::State,
    response::{IntoResponse as _, Response},
};
use chrono::NaiveDate;
use endpoints::{DB_GET_TRANSACTIONS_BY_API_KEY, DB_GET_TRANSACTIONS_BY_USER_ID};
use h2c_client::utils::AxumHttpClient as _;
use hyper::{Method, StatusCode};
use serde::{Deserialize, Serialize};

use crate::{auth_middleware::UserId, AppState, API_KEY_SECRET};

const DEFAULT_LIMIT: u64 = 32;

// queries

#[derive(Deserialize)]
pub struct GetTransactionByUserIdQuery {
    is_sub_key: Option<bool>,
    date: Option<NaiveDate>,
    id_less_than: Option<u64>,
    limit: Option<u64>,
}

#[derive(Deserialize)]
pub struct GetTransactionByApiKeyIdQuery {
    api_key: String,
    date: Option<NaiveDate>,
    id_less_than: Option<u64>,
    limit: Option<u64>,
}

// db-queries

#[derive(Serialize)]
pub struct GetTransactionByUserIdQueryDB {
    user_id: u32,
    is_sub_key: Option<bool>,
    date: Option<NaiveDate>,
    id_less_than: Option<u64>,
    limit: u64,
}

#[derive(Serialize)]
struct GetTransactionByApiKeyIdQueryDB<'a> {
    api_key_id: &'a RandBytes,
    date: Option<NaiveDate>,
    id_less_than: Option<u64>,
    limit: u64,
}

// handlers

pub async fn get_transactions(
    State(app): State<AppState>,
    UserId(user_id): UserId,
    req: Bytes,
) -> Response {
    if let Ok(params) = serde_json::from_slice::<GetTransactionByApiKeyIdQuery>(req.as_ref()) {
        // check that this is a valid api key belonging to this user
        if let Ok(api_key_info) = API_KEY_SECRET.verify(user_id, &params.api_key) {
            get_transactions_by_api_key(&app, &api_key_info, &params).await
        } else {
            StatusCode::UNAUTHORIZED.into_response()
        }
    } else if let Ok(params) = serde_json::from_slice::<GetTransactionByUserIdQuery>(req.as_ref()) {
        get_transactions_by_user_id(&app, user_id, &params).await
    } else {
        StatusCode::BAD_REQUEST.into_response()
    }
}

// utils

async fn get_transactions_by_api_key(
    app: &AppState,
    api_key_info: &ApiKeyInfo,
    params: &GetTransactionByApiKeyIdQuery,
) -> Response {
    app.db_client
        .request_json(
            Method::GET,
            &DB_GET_TRANSACTIONS_BY_API_KEY,
            &GetTransactionByApiKeyIdQueryDB {
                api_key_id: &api_key_info.key,
                date: params.date,
                id_less_than: params.id_less_than,
                limit: params.limit.unwrap_or(DEFAULT_LIMIT),
            },
        )
        .await
}

async fn get_transactions_by_user_id(
    app: &AppState,
    user_id: u32,
    params: &GetTransactionByUserIdQuery,
) -> Response {
    app.db_client
        .request_json(
            Method::GET,
            &DB_GET_TRANSACTIONS_BY_USER_ID,
            &GetTransactionByUserIdQueryDB {
                user_id,
                is_sub_key: params.is_sub_key,
                date: params.date,
                id_less_than: params.id_less_than,
                limit: params.limit.unwrap_or(DEFAULT_LIMIT),
            },
        )
        .await
}
