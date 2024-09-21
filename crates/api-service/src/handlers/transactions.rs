use auth::RandBytes;
use axum::{
    body::Bytes,
    extract::State,
    response::{IntoResponse as _, Response},
};
use chrono::NaiveDateTime;
use endpoints::{DB_GET_TRANSACTIONS_BY_API_KEY, DB_GET_TRANSACTIONS_BY_USER_ID};
use h2c_client::utils::AxumHttpClient as _;
use hyper::{Method, StatusCode};
use serde::{Deserialize, Serialize};

use crate::{auth_middleware::UserId, AppState, API_KEY_SECRET};

#[derive(Deserialize)]
pub struct IsByUserId {
    user_id: u32,
}

#[derive(Deserialize)]
pub struct GetTransactionByApiKey {
    api_key: String,
    date: NaiveDateTime,
    id_less_than: Option<u64>,
    limit: u64,
}

#[derive(Serialize)]
struct ListTransactionByApiKeyId {
    api_key_id: RandBytes,
    date: NaiveDateTime,
    id_less_than: Option<u64>,
    limit: u64,
}

pub async fn get_transactions(
    State(app): State<AppState>,
    UserId(user_id): UserId,
    req: Bytes,
) -> Response {
    if let Some(params) = serde_json::from_slice::<IsByUserId>(req.as_ref()).ok() {
        if user_id != params.user_id {
            app.db_client
                .request_bytes(Method::GET, &DB_GET_TRANSACTIONS_BY_USER_ID, req)
                .await
        } else {
            StatusCode::UNAUTHORIZED.into_response()
        }
    } else if let Some(params) = serde_json::from_slice::<GetTransactionByApiKey>(req.as_ref()).ok()
    {
        if let Ok(api_key_info) = API_KEY_SECRET.verify(user_id, &params.api_key) {
            app.db_client
                .request_json(
                    Method::GET,
                    &DB_GET_TRANSACTIONS_BY_API_KEY,
                    &ListTransactionByApiKeyId {
                        api_key_id: api_key_info.key,
                        date: params.date,
                        id_less_than: params.id_less_than,
                        limit: params.limit,
                    },
                )
                .await
        } else {
            StatusCode::UNAUTHORIZED.into_response()
        }
    } else {
        StatusCode::BAD_REQUEST.into_response()
    }
}
