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

#[derive(FromQueryResult, Serialize)]
pub struct ApiKeyReturn {
    pub created_at: DateTimeUtc,
    pub updated_at: DateTimeUtc,
    pub full_key: String,
    pub model_black_white_list: Option<String>,
    pub tag: Option<String>,
    pub credit: Option<Decimal>,
    pub accumulated_topup: Option<Decimal>,
}

/// List api keys
pub async fn list_api_keys(State(db): State<DatabaseConnection>, user_id: Bytes) -> Response {
    let user_id_be_bytes: Result<[u8; 8], _> = user_id.as_ref().try_into();
    let user_id = match user_id_be_bytes {
        Ok(be) => u64::from_be_bytes(be),
        Err(e) => {
            log::error!("error reading user_id in `list_api_keys`: {}", e);
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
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

async fn list_api_keys_txn<C: ConnectionTrait>(
    txn: &C,
    user_id: u64,
) -> Result<Vec<ApiKeyReturn>, DbErr> {
    ApiKey::find()
        .filter(api_key::Column::UserId.eq(user_id as i32))
        .select_only()
        .columns([
            api_key::Column::CreatedAt,
            api_key::Column::UpdatedAt,
            api_key::Column::FullKey,
            api_key::Column::ModelBlackWhiteList,
            api_key::Column::Tag,
            api_key::Column::Credit,
            api_key::Column::AccumulatedTopup,
        ])
        .into_model::<ApiKeyReturn>()
        .all(txn)
        .await
}
