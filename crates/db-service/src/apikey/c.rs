use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use entity::api_key;
use sea_orm::{prelude::*, Set};
use serde::Deserialize;

use crate::{
    account::{deduct_credit_txn, handle_deduct_credit_error},
    begin_txn, commit_txn,
};

use super::ApiKeyId;

#[derive(Deserialize)]
pub struct CreateApiKey {
    id: ApiKeyId,
    full_key: String,
    user_id: u64,
    model_black_white_list: Option<String>,
    tag: Option<String>,
}

/// Creating an api key (not a subkey).
pub async fn create_main_api_key(
    State(db): State<DatabaseConnection>,
    Json(create): Json<CreateApiKey>,
) -> Response {
    if let Err(e) = create_api_key_txn(
        &db,
        create.id,
        create.full_key,
        create.user_id,
        create.model_black_white_list,
        create.tag,
    )
    .await
    {
        return handle_create_api_key_error(e);
    }
    StatusCode::CREATED.into_response()
}

#[derive(Deserialize)]
pub struct CreateSubApiKey {
    id: ApiKeyId,
    full_key: String,
    user_id: u64,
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
    if let Err(e) = deduct_credit_txn(&txn, create.user_id, create.initial_credit).await {
        return handle_deduct_credit_error(e);
    }

    // create api key (check api key limit)
    if let Err(e) = create_sub_api_key_txn(
        &txn,
        create.id,
        create.full_key,
        create.user_id,
        create.model_black_white_list,
        create.tag,
        create.initial_credit,
    )
    .await
    {
        return handle_create_api_key_error(e);
    };

    commit_txn!(txn);

    StatusCode::CREATED.into_response()
}

async fn create_api_key_txn<C: ConnectionTrait>(
    txn: &C,
    id: ApiKeyId,
    full_key: String,
    user_id: u64,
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
    id: ApiKeyId,
    full_key: String,
    user_id: u64,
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
        accumulated_topup: Set(Some(initial_credit)),
        ..Default::default()
    }
    .insert(txn)
    .await
}

fn handle_create_api_key_error(e: DbErr) -> Response {
    if let DbErr::Exec(RuntimeErr::SqlxError(SqlxError::Database(ref db_err))) = e {
        // exceed api key limit.
        if db_err.code().is_some_and(|code| code == "45000") {
            return (StatusCode::PAYMENT_REQUIRED, db_err.message().to_string()).into_response();
        }
    }
    log::error!("error creating new api key: {e}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "failed to create api key",
    )
        .into_response()
}
