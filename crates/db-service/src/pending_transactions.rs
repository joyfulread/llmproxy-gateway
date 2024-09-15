use axum::{
    body::Bytes,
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

use crate::{begin_txn, commit_txn};

#[derive(FromQueryResult)]
struct ApiKeyInfo {
    user_id: i32,
    accumulated_topup: Decimal,
    sub_api_key_accumulated_topup: Option<Decimal>,
}

/// This response is returned to the policy service to
/// determine the limits of the apikey.
#[derive(Serialize, Deserialize)]
pub struct PendingTransactionResponse {
    /// The id used for tracking the transaction.
    transaction_id: u64,
    /// The id of the user who owns the api key.
    user_id: u32,
    /// Historical accumulated topup of the user.
    accumulated_topup: Decimal,
    /// Historical accumulated topup of the sub api key.
    sub_api_key_accumulated_topup: Option<Decimal>,
}

pub async fn create_pending_transaction(
    State(db): State<DatabaseConnection>,
    api_key_id: Bytes,
) -> Response {
    let txn = begin_txn!(db);

    // lookup api key
    let api_key_info = match ApiKey::find()
        .filter(api_key::Column::Id.eq(api_key_id.as_ref()))
        .select_only()
        .column(api_key::Column::UserId)
        .column(account::Column::AccumulatedTopup)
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

    // create pending transaction
    let pending_transaction = match create_pending_transaction_txn(
        &txn,
        api_key_info.user_id as u32,
        api_key_id,
        api_key_info.sub_api_key_accumulated_topup.is_some(),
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
            transaction_id: pending_transaction.id as u64,
            user_id: api_key_info.user_id as u32,
            accumulated_topup: api_key_info.accumulated_topup,
            sub_api_key_accumulated_topup: api_key_info.sub_api_key_accumulated_topup,
        }),
    )
        .into_response()
}

async fn create_pending_transaction_txn<C: ConnectionTrait>(
    txn: &C,
    user_id: u32,
    api_key_id: Bytes,
    is_sub_key: bool,
) -> Result<pending_transactions::Model, DbErr> {
    pending_transactions::ActiveModel {
        user_id: Set(user_id as i32),
        api_key_id: Set(api_key_id.to_vec()),
        is_sub_key: Set(is_sub_key as i8),
        ..Default::default()
    }
    .insert(txn)
    .await
}
