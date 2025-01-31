use auth::RandBytes;
use axum::{
    extract::{Json, State},
    http::StatusCode,
    response::{IntoResponse as _, Response},
};
use entity::{
    account, api_key, pending_transactions,
    prelude::{Account, ApiKey},
};
use sea_orm::{
    prelude::*, sqlx::types::Decimal, ConnectionTrait, DatabaseConnection, EntityTrait,
    FromQueryResult, QuerySelect as _, Set,
};
use serde::{Deserialize, Serialize};

use crate::{
    account::deduct_credit_fail_if_insufficient_txn,
    apikey::{deduct_sub_api_key_fail_if_insufficient_txn, ApiKeyId},
    utils::{begin_txn, commit_txn, handle_sql_error},
};

#[derive(FromQueryResult)]
struct ApiKeyInfo {
    user_id: i32,
    credit: Decimal,
    accumulated_topup: Decimal,
    sub_api_key_credit: Option<Decimal>,
    sub_api_key_accumulated_topup: Option<Decimal>,
    model_black_white_list: Option<String>,
}

/// This response is returned to the policy service to
/// determine the limits of the apikey.
#[derive(Serialize)]
pub struct PendingTransactionResponse {
    /// The id used for tracking the transaction.
    transaction_id: u64,
    /// Historical accumulated topup of the user.
    accumulated_topup: Decimal,
    /// Historical accumulated topup of the sub api key.
    sub_api_key_accumulated_topup: Option<Decimal>,
    /// Blacklist and whitelist of the model.
    model_black_white_list: Option<String>,
}

#[derive(Deserialize)]
pub struct CreatePendingTransactionRequest {
    api_key_id: ApiKeyId,
    is_sub_key: bool,
    user_id: u32,
    minimum_credit: Decimal,
}

pub async fn create_pending_transaction(
    State(db): State<DatabaseConnection>,
    Json(create): Json<CreatePendingTransactionRequest>,
) -> Result<Response, Response> {
    let txn = begin_txn(&db).await?;

    try_deduct_minimal_credit_txn(&txn, &create).await?;

    let api_key_info = gather_api_key_info(&txn, &create.api_key_id).await?;

    check_api_key_info(&create, &api_key_info)?;

    let pending_transaction = create_pending_transaction_txn(
        &txn,
        create.user_id,
        create.api_key_id,
        create.minimum_credit,
    )
    .await
    .map_err(|ref e| {
        log::error!("failed to create pending transaction: {e}");
        handle_sql_error(e, StatusCode::INTERNAL_SERVER_ERROR)
    })?;

    commit_txn(txn).await?;

    Ok((
        StatusCode::CREATED,
        Json(PendingTransactionResponse {
            transaction_id: pending_transaction.id,
            accumulated_topup: api_key_info.accumulated_topup,
            sub_api_key_accumulated_topup: api_key_info.sub_api_key_accumulated_topup,
            model_black_white_list: api_key_info.model_black_white_list,
        }),
    )
        .into_response())
}

async fn create_pending_transaction_txn<C: ConnectionTrait>(
    txn: &C,
    user_id: u32,
    api_key_id: ApiKeyId,
    initial_frozen_credit: Decimal,
) -> Result<pending_transactions::Model, DbErr> {
    pending_transactions::ActiveModel {
        user_id: Set(user_id as i32),
        api_key_id: Set(api_key_id.to_vec()),
        frozen_credit: Set(initial_frozen_credit),
        ..Default::default()
    }
    .insert(txn)
    .await
}

async fn try_deduct_minimal_credit_txn<C: ConnectionTrait>(
    txn: &C,
    create: &CreatePendingTransactionRequest,
) -> Result<(), Response> {
    if create.is_sub_key {
        deduct_sub_api_key_fail_if_insufficient_txn(txn, create.api_key_id, create.minimum_credit)
            .await
    } else {
        deduct_credit_fail_if_insufficient_txn(txn, create.user_id, create.minimum_credit).await
    }
    .map_err(|ref e| {
        log::error!("failed to deduct minimal credit: {e}");
        handle_sql_error(e, StatusCode::PAYMENT_REQUIRED)
    })?;
    Ok(())
}

fn check_api_key_info(
    create: &CreatePendingTransactionRequest,
    api_key_info: &ApiKeyInfo,
) -> Result<(), Response> {
    check_credit_positive(api_key_info)?;
    check_data_consistency(create, api_key_info)?;
    Ok(())
}

fn check_credit_positive(api_key_info: &ApiKeyInfo) -> Result<(), Response> {
    let credit = api_key_info
        .sub_api_key_credit
        .unwrap_or(api_key_info.credit);
    if credit.is_sign_positive() {
        Ok(())
    } else {
        log::error!("got zero or no credit");
        Err(StatusCode::PAYMENT_REQUIRED.into_response())
    }
}

fn check_data_consistency(
    create: &CreatePendingTransactionRequest,
    api_key_info: &ApiKeyInfo,
) -> Result<(), Response> {
    if create.is_sub_key != api_key_info.sub_api_key_credit.is_some() {
        log::error!("inconsistent sub api key data");
        Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
    } else if create.user_id as i32 != api_key_info.user_id {
        log::error!("api key user id mismatch");
        Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
    } else {
        Ok(())
    }
}

async fn gather_api_key_info<C: ConnectionTrait>(
    txn: &C,
    api_key_id: &RandBytes,
) -> Result<ApiKeyInfo, Response> {
    match ApiKey::find()
        .filter(api_key::Column::Id.eq(api_key_id.as_ref()))
        .select_only()
        .column(api_key::Column::UserId)
        .column(api_key::Column::ModelBlackWhiteList)
        .column(account::Column::Credit)
        .column(account::Column::AccumulatedTopup)
        .column_as(api_key::Column::Credit, "sub_api_key_credit")
        .column_as(
            api_key::Column::AccumulatedTopup,
            "sub_api_key_accumulated_topup",
        )
        .left_join(Account)
        .into_model::<ApiKeyInfo>()
        .one(txn)
        .await
    {
        Ok(None) => Err(StatusCode::NOT_FOUND.into_response()),
        Ok(Some(info)) => Ok(info),
        Err(e) => {
            log::error!("error looking up api key: {e}");
            Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
    }
}
