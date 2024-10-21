use auth::RandBytes;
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

#[derive(Deserialize)]
pub struct GetTransactionByUserIdParams {
    is_sub_key: Option<bool>,
    date: Option<NaiveDate>,
    id_less_than: Option<u64>,
    limit: Option<u64>,
}

#[derive(Deserialize)]
pub struct GetTransactionByApiKeyParams {
    api_key: String,
    date: Option<NaiveDate>,
    id_less_than: Option<u64>,
    limit: Option<u64>,
}

pub async fn get_transactions(
    State(app): State<AppState>,
    UserId(user_id): UserId,
    req: Bytes,
) -> Response {
    if let Ok(params) = serde_json::from_slice::<GetTransactionByApiKeyParams>(req.as_ref()) {
        if let Ok(api_key_info) = API_KEY_SECRET.verify(user_id, &params.api_key) {
            app.db_client
                .request_json(
                    Method::GET,
                    &DB_GET_TRANSACTIONS_BY_API_KEY,
                    &ListTransactionByApiKeyId {
                        api_key_id: &api_key_info.key,
                        date: params.date,
                        id_less_than: params.id_less_than,
                        limit: params.limit.unwrap_or(DEFAULT_LIMIT),
                    },
                )
                .await
        } else {
            StatusCode::UNAUTHORIZED.into_response()
        }
    } else if let Ok(params) = serde_json::from_slice::<GetTransactionByUserIdParams>(req.as_ref())
    {
        app.db_client
            .request_json(
                Method::GET,
                &DB_GET_TRANSACTIONS_BY_USER_ID,
                &ListTransactionByUserId {
                    user_id,
                    is_sub_key: params.is_sub_key,
                    date: params.date,
                    id_less_than: params.id_less_than,
                    limit: params.limit.unwrap_or(DEFAULT_LIMIT),
                },
            )
            .await
    } else {
        StatusCode::BAD_REQUEST.into_response()
    }
}

#[derive(Serialize)]
pub struct ListTransactionByUserId {
    user_id: u32,
    is_sub_key: Option<bool>,
    date: Option<NaiveDate>,
    id_less_than: Option<u64>,
    limit: u64,
}

#[derive(Serialize)]
struct ListTransactionByApiKeyId<'a> {
    api_key_id: &'a RandBytes,
    date: Option<NaiveDate>,
    id_less_than: Option<u64>,
    limit: u64,
}
