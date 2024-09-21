use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use chrono::Utc;
use entity::api_key;
use sea_orm::{prelude::*, Set};
use serde::Deserialize;

use crate::{account::deduct_account_txn, begin_txn, commit_txn, utils::handle_sql_error};

use super::ApiKeyId;

#[derive(Deserialize)]
pub struct CreateApiKey {
    id: ApiKeyId,
    full_key: String,
    user_id: u32,
    model_black_white_list: Option<String>,
    tag: Option<String>,
}

/// Creating an api key (not a subkey).
pub async fn create_main_api_key(
    State(db): State<DatabaseConnection>,
    Json(create): Json<CreateApiKey>,
) -> Response {
    if let Err(ref e) = create_api_key_txn(
        &db,
        &create.id,
        create.full_key,
        create.user_id,
        create.model_black_white_list,
        create.tag,
    )
    .await
    {
        return handle_sql_error(e, StatusCode::INTERNAL_SERVER_ERROR);
    }
    StatusCode::CREATED.into_response()
}

#[derive(Deserialize)]
pub struct CreateSubApiKey {
    id: ApiKeyId,
    full_key: String,
    user_id: u32,
    model_black_white_list: Option<String>,
    tag: Option<String>,
    initial_credit: Decimal,
}

pub async fn create_sub_api_key(
    State(db): State<DatabaseConnection>,
    Json(create): Json<CreateSubApiKey>,
) -> Response {
    // begin transaction
    let txn = begin_txn!(db);

    if create.initial_credit.is_sign_negative() {
        return StatusCode::BAD_REQUEST.into_response();
    }

    // deduct credit from account
    if let Err(ref e) = deduct_account_txn(&txn, create.user_id, create.initial_credit).await {
        return handle_sql_error(e, StatusCode::PAYMENT_REQUIRED);
    }

    // create api key (check api key limit)
    if let Err(ref e) = create_sub_api_key_txn(
        &txn,
        &create.id,
        create.full_key,
        create.user_id,
        create.model_black_white_list,
        create.tag,
        create.initial_credit,
    )
    .await
    {
        return handle_sql_error(e, StatusCode::INTERNAL_SERVER_ERROR);
    };

    commit_txn!(txn);

    StatusCode::CREATED.into_response()
}

async fn create_api_key_txn<C: ConnectionTrait>(
    txn: &C,
    id: &ApiKeyId,
    full_key: String,
    user_id: u32,
    model_black_white_list: Option<String>,
    tag: Option<String>,
) -> Result<api_key::Model, DbErr> {
    api_key::ActiveModel {
        id: Set(id.into()),
        full_key: Set(full_key),
        user_id: Set(user_id as i32),
        model_black_white_list: Set(model_black_white_list),
        tag: Set(tag),
        ..Default::default()
    }
    .insert(txn)
    .await
}

async fn create_sub_api_key_txn<C: ConnectionTrait>(
    txn: &C,
    id: &ApiKeyId,
    full_key: String,
    user_id: u32,
    model_black_white_list: Option<String>,
    tag: Option<String>,
    initial_credit: Decimal,
) -> Result<api_key::Model, DbErr> {
    api_key::ActiveModel {
        id: Set(id.into()),
        full_key: Set(full_key),
        user_id: Set(user_id as i32),
        model_black_white_list: Set(model_black_white_list),
        tag: Set(tag),
        credit: Set(Some(initial_credit)),
        last_topup_time: Set(Some(Utc::now())),
        accumulated_topup: Set(Some(initial_credit)),
        ..Default::default()
    }
    .insert(txn)
    .await
}
