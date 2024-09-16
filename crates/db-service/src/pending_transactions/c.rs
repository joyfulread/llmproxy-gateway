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
    credit: Decimal,
    accumulated_topup: Decimal,
    sub_api_key_credit: Option<Decimal>,
    sub_api_key_accumulated_topup: Option<Decimal>,
}

/// This response is returned to the policy service to
/// determine the limits of the apikey.
#[derive(Serialize, Deserialize)]
pub struct PendingTransactionResponse {
    /// The id used for tracking the transaction.
    transaction_id: u64,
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

    // Lookup api key.
    let api_key_info = match ApiKey::find()
        .filter(api_key::Column::Id.eq(api_key_id.as_ref()))
        .select_only()
        .column(api_key::Column::UserId)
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

    // create pending transaction
    let pending_transaction =
        match create_pending_transaction_txn(&txn, api_key_info.user_id as u32, api_key_id).await {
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
        }),
    )
        .into_response()
}

async fn create_pending_transaction_txn<C: ConnectionTrait>(
    txn: &C,
    user_id: u32,
    api_key_id: Bytes,
) -> Result<pending_transactions::Model, DbErr> {
    pending_transactions::ActiveModel {
        user_id: Set(user_id as i32),
        api_key_id: Set(api_key_id.to_vec()),
        ..Default::default()
    }
    .insert(txn)
    .await
}
