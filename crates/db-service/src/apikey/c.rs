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
    account::deduct_credit_fail_if_insufficient_txn,
    utils::{begin_txn, commit_txn, handle_sql_error},
};

use super::ApiKeyId;

#[derive(Deserialize)]
pub struct CreateApiKey {
    id: ApiKeyId,
    full_key: String,
    user_id: u32,
    model_black_white_list: Option<String>,
    tag: Option<String>,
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

pub async fn create_main_api_key(
    State(db): State<DatabaseConnection>,
    Json(create): Json<CreateApiKey>,
) -> Result<Response, Response> {
    create_api_key_txn(&db, create).await.map_err(|ref e| {
        log::error!("error creating api key: {e}");
        handle_sql_error(e, StatusCode::PAYMENT_REQUIRED)
    })?;
    Ok(StatusCode::CREATED.into_response())
}

pub async fn create_sub_api_key(
    State(db): State<DatabaseConnection>,
    Json(create): Json<CreateSubApiKey>,
) -> Result<Response, Response> {
    let txn = begin_txn(&db).await?;

    deduct_credit_fail_if_insufficient_txn(&txn, create.user_id, create.initial_credit)
        .await
        .map_err(|ref e| {
            log::error!("error deduct account credit: {e}");
            handle_sql_error(e, StatusCode::PAYMENT_REQUIRED)
        })?;

    create_sub_api_key_txn(&txn, create)
        .await
        .map_err(|ref e| {
            log::error!("error create sub api key: {e}");
            handle_sql_error(e, StatusCode::PAYMENT_REQUIRED)
        })?;

    commit_txn(txn).await?;

    Ok(StatusCode::CREATED.into_response())
}

async fn create_api_key_txn<C: ConnectionTrait>(
    txn: &C,
    create: CreateApiKey,
) -> Result<api_key::Model, DbErr> {
    api_key::ActiveModel {
        id: Set(create.id.into()),
        full_key: Set(create.full_key),
        user_id: Set(create.user_id as i32),
        model_black_white_list: Set(create.model_black_white_list),
        tag: Set(create.tag),
        ..Default::default()
    }
    .insert(txn)
    .await
}

/// API KEY LIMIT is checked by hook.
async fn create_sub_api_key_txn<C: ConnectionTrait>(
    txn: &C,
    create: CreateSubApiKey,
) -> Result<api_key::Model, DbErr> {
    api_key::ActiveModel {
        id: Set(create.id.into()),
        full_key: Set(create.full_key),
        user_id: Set(create.user_id as i32),
        model_black_white_list: Set(create.model_black_white_list),
        tag: Set(create.tag),
        credit: Set(Some(create.initial_credit)),
        accumulated_topup: Set(Some(create.initial_credit)),
        ..Default::default()
    }
    .insert(txn)
    .await
}
