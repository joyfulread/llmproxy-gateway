use axum::{extract::State, response::Response, Json};
use entity::{pending_transactions, prelude::PendingTransactions};
use sea_orm::{prelude::*, UpdateResult};
use serde::Deserialize;

use crate::{
    account::deduct_account_txn, apikey::deduct_sub_api_key_txn, begin_txn, commit_txn,
    utils::handle_sql_error,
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
) -> Response {
    if freeze.amount.is_sign_negative() {
        return StatusCode::BAD_REQUEST.into_response();
    }

    let txn = begin_txn!(db);

    let deduct_result = match freeze.credit_type {
        CreditType::Main(user_id) => deduct_account_txn(&txn, user_id, freeze.amount).await,
        CreditType::SubApiKey(api_key_id) => {
            deduct_sub_api_key_txn(&txn, api_key_id, freeze.amount).await
        }
    };

    if let Err(e) = deduct_result {
        return handle_sql_error(&e, StatusCode::PAYMENT_REQUIRED);
    }

    let add_result = add_to_pending_transaction(&txn, freeze.txid, freeze.amount).await;

    if let Ok(UpdateResult { rows_affected: 0 }) = add_result {
        return StatusCode::NOT_FOUND.into_response();
    } else if let Err(e) = add_result {
        log::error!("failed to add to pending transaction: {e}");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    commit_txn!(txn);

    StatusCode::OK.into_response()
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
