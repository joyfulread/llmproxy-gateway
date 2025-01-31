use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse as _, Response},
    Json,
};
use entity::{pending_transactions, prelude::PendingTransactions};
use sea_orm::{prelude::*, UpdateResult};
use serde::Deserialize;

use crate::{
    account::deduct_credit_fail_if_insufficient_txn,
    apikey::deduct_sub_api_key_fail_if_insufficient_txn,
    utils::{begin_txn, commit_txn, handle_sql_error},
};

use super::CreditType;

#[derive(Deserialize)]
pub struct FreezeCredit {
    txid: u64,
    credit_type: CreditType,
    amount: Decimal,
}

pub async fn freeze_credit(
    State(db): State<DatabaseConnection>,
    Json(freeze): Json<FreezeCredit>,
) -> Result<Response, Response> {
    if freeze.amount.is_sign_negative() {
        return Err(StatusCode::BAD_REQUEST.into_response());
    }

    let txn = begin_txn(&db).await?;

    match freeze.credit_type {
        CreditType::Main(user_id) => {
            deduct_credit_fail_if_insufficient_txn(&txn, user_id, freeze.amount).await
        }
        CreditType::SubApiKey(api_key_id) => {
            deduct_sub_api_key_fail_if_insufficient_txn(&txn, api_key_id, freeze.amount).await
        }
    }
    .map_err(|ref e| handle_sql_error(e, StatusCode::PAYMENT_REQUIRED))?;

    match add_to_pending_transaction(&txn, freeze.txid, freeze.amount).await {
        Ok(UpdateResult { rows_affected: 0 }) => Err(StatusCode::NOT_FOUND.into_response()),
        Err(ref e) => {
            log::error!("failed to add to pending transaction: {e}");
            Err(handle_sql_error(e, StatusCode::INTERNAL_SERVER_ERROR))
        }
        _ => {
            commit_txn(txn).await?;
            Ok(StatusCode::OK.into_response())
        }
    }
}

async fn add_to_pending_transaction<C: ConnectionTrait>(
    txn: &C,
    txid: u64,
    amount: Decimal,
) -> Result<UpdateResult, DbErr> {
    PendingTransactions::update_many()
        .filter(pending_transactions::Column::Id.eq(txid))
        .col_expr(
            pending_transactions::Column::FrozenCredit,
            Expr::col(pending_transactions::Column::FrozenCredit).add(amount),
        )
        .exec(txn)
        .await
}
