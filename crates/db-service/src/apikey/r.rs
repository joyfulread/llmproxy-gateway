use axum::{
    body::Bytes,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use entity::{api_key, prelude::ApiKey};
use sea_orm::{prelude::*, FromQueryResult, QuerySelect};
use serde::Serialize;

use crate::utils::{get_api_key_id_from_bytes, get_user_id_from_bytes};

use super::ApiKeyId;

#[derive(FromQueryResult, Serialize)]
pub struct ApiKeyReturn {
    pub created_at: DateTimeUtc,
    pub full_key: String,
    pub tag: Option<String>,
    pub credit: Option<Decimal>,
}

#[derive(FromQueryResult, Serialize)]
pub struct ApiKeyFullDetails {
    pub created_at: DateTimeUtc,
    pub updated_at: DateTimeUtc,
    pub full_key: String,
    pub model_black_white_list: Option<String>,
    pub tag: Option<String>,
    pub credit: Option<Decimal>,
    pub accumulated_topup: Option<Decimal>,
    pub sub_key_last_used: Option<DateTimeUtc>,
}

/// List api keys.
pub async fn list_api_keys(State(db): State<DatabaseConnection>, user_id: Bytes) -> Response {
    let user_id = match get_user_id_from_bytes(user_id) {
        Err(rsp) => return rsp,
        Ok(user_id) => user_id,
    };
    let api_keys = match list_api_keys_txn(&db, user_id).await {
        Ok(keys) => keys,
        Err(e) => {
            log::error!("error listing api key: {}", e);
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    (StatusCode::OK, Json(api_keys)).into_response()
}

/// Get api details.
pub async fn get_api_key_details(
    State(db): State<DatabaseConnection>,
    api_key_id: Bytes,
) -> Response {
    let api_key_id = match get_api_key_id_from_bytes(api_key_id) {
        Err(rsp) => return rsp,
        Ok(api_key_id) => api_key_id,
    };
    match find_api_key_txn(&db, &api_key_id).await {
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Ok(Some(details)) => (StatusCode::OK, Json(details)).into_response(),
        Err(e) => {
            log::error!("error listing api key: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn list_api_keys_txn<C: ConnectionTrait>(
    txn: &C,
    user_id: u32,
) -> Result<Vec<ApiKeyReturn>, DbErr> {
    ApiKey::find()
        .filter(api_key::Column::UserId.eq(user_id as i32))
        .select_only()
        .columns([
            api_key::Column::CreatedAt,
            api_key::Column::FullKey,
            api_key::Column::Tag,
            api_key::Column::Credit,
        ])
        .into_model::<ApiKeyReturn>()
        .all(txn)
        .await
}

async fn find_api_key_txn<C: ConnectionTrait>(
    txn: &C,
    api_key_id: &ApiKeyId,
) -> Result<Option<ApiKeyFullDetails>, DbErr> {
    ApiKey::find()
        .filter(api_key::Column::Id.eq(api_key_id.as_ref()))
        .select_only()
        .columns([
            api_key::Column::CreatedAt,
            api_key::Column::UpdatedAt,
            api_key::Column::FullKey,
            api_key::Column::ModelBlackWhiteList,
            api_key::Column::Tag,
            api_key::Column::Credit,
            api_key::Column::AccumulatedTopup,
            api_key::Column::SubKeyLastUsed,
        ])
        .into_model::<ApiKeyFullDetails>()
        .one(txn)
        .await
}
