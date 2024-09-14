use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use entity::{api_key, sub_api_key};
use sea_orm::{prelude::*, Set};
use serde::Deserialize;

use crate::{
    account::{deduct_credit_txn, handle_deduct_credit_error},
    begin_txn, commit_txn,
};

#[derive(Deserialize)]
pub struct CreateApiKey {
    id: Vec<u8>,
    full_key: String,
    user_id: u64,
    model_black_white_list: Option<String>,
    name: Option<String>,
}

/// Creating an api key (not a subkey).
pub async fn create_main_apikey(
    State(db): State<DatabaseConnection>,
    Json(create): Json<CreateApiKey>,
) -> Response {
    log::info!("create_main_apikey");
    let create_response = create_api_key_txn(
        &db,
        create.id,
        create.full_key,
        create.user_id,
        create.model_black_white_list,
        create.name,
    )
    .await;
    if let Err(e) = create_response {
        return handle_create_api_key_error(e);
    }
    StatusCode::CREATED.into_response()
}

#[derive(Deserialize)]
pub struct CreateSubApiKey {
    id: Vec<u8>,
    full_key: String,
    user_id: u64,
    model_black_white_list: Option<String>,
    name: Option<String>,
    initial_credit: Decimal,
}

pub async fn create_sub_apikey(
    State(db): State<DatabaseConnection>,
    Json(create): Json<CreateSubApiKey>,
) -> Response {
    // begin transaction
    let txn = begin_txn!(db);

    if create.initial_credit.is_sign_negative() {
        return StatusCode::BAD_REQUEST.into_response();
    }

    // create api key (check api key limit)
    let api_key = match create_api_key_txn(
        &txn,
        create.id,
        create.full_key,
        create.user_id,
        create.model_black_white_list,
        create.name,
    )
    .await
    {
        Ok(key) => key,
        Err(e) => {
            return handle_create_api_key_error(e);
        }
    };

    // deduct credit from account
    if let Err(e) = deduct_credit_txn(&txn, create.user_id, create.initial_credit).await {
        return handle_deduct_credit_error(e);
    }

    // create sub api key
    if let Err(e) = create_sub_api_key_txn(&txn, api_key.id, create.initial_credit).await {
        log::error!("error creating sub api key: {e}");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    commit_txn!(txn);

    StatusCode::CREATED.into_response()
}

async fn create_api_key_txn<C: ConnectionTrait>(
    txn: &C,
    id: Vec<u8>,
    full_key: String,
    user_id: u64,
    model_black_white_list: Option<String>,
    name: Option<String>,
) -> Result<api_key::Model, DbErr> {
    api_key::ActiveModel {
        id: Set(id),
        full_key: Set(full_key),
        user_id: Set(user_id as i32),
        model_black_white_list: Set(model_black_white_list),
        name: Set(name),
        ..Default::default()
    }
    .insert(txn)
    .await
}

async fn create_sub_api_key_txn<C: ConnectionTrait>(
    txn: &C,
    id: Vec<u8>,
    credit: Decimal,
) -> Result<sub_api_key::Model, DbErr> {
    sub_api_key::ActiveModel {
        id: Set(id),
        credit: Set(credit),
        accumulated_topup: Set(credit),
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
