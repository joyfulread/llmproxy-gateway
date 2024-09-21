use axum::{
    extract::{Json, State},
    response::Response,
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
    account::deduct_account_txn,
    apikey::{deduct_sub_api_key_txn, ApiKeyId},
    begin_txn, commit_txn,
    utils::handle_sql_error,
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
) -> Response {
    let txn = begin_txn!(db);

    // Deduct the minimum credit from the account.
    if create.is_sub_key {
        if let Err(e) = deduct_sub_api_key_txn(&txn, create.api_key_id, create.minimum_credit).await
        {
            return handle_sql_error(&e, StatusCode::PAYMENT_REQUIRED);
        }
    } else if let Err(e) = deduct_account_txn(&txn, create.user_id, create.minimum_credit).await {
        return handle_sql_error(&e, StatusCode::PAYMENT_REQUIRED);
    }

    // Gather api key info.
    let api_key_info = match ApiKey::find()
        .filter(api_key::Column::Id.eq(create.api_key_id.as_ref()))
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
        .one(&txn)
        .await
    {
        Ok(None) => {
            return StatusCode::NOT_FOUND.into_response();
        }
        Ok(Some(info)) => info,
        Err(e) => {
            log::error!("error looking up api key: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    // If the credit is not positive, prevent creation of new pending transaction.
    let credit = api_key_info
        .sub_api_key_credit
        .unwrap_or(api_key_info.credit);
    if credit.is_zero() || credit.is_sign_negative() {
        return StatusCode::PAYMENT_REQUIRED.into_response();
    }

    // Check if data is consistent.
    if create.is_sub_key != api_key_info.sub_api_key_credit.is_some() {
        log::error!("inconsistent sub api key data");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if create.user_id as i32 != api_key_info.user_id {
        log::error!("api key user id mismatch");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    // create pending transaction
    let pending_transaction = match create_pending_transaction_txn(
        &txn,
        create.user_id,
        create.api_key_id,
        create.minimum_credit,
    )
    .await
    {
        Ok(p) => p,
        Err(e) => {
            log::error!("error creating pending transaction: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    commit_txn!(txn);

    (
        StatusCode::CREATED,
        Json(PendingTransactionResponse {
            transaction_id: pending_transaction.id,
            accumulated_topup: api_key_info.accumulated_topup,
            sub_api_key_accumulated_topup: api_key_info.sub_api_key_accumulated_topup,
            model_black_white_list: api_key_info.model_black_white_list,
        }),
    )
        .into_response()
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
