use axum::{extract::State, response::Response, Json};
use entity::{pending_transactions, prelude::PendingTransactions};
use sea_orm::{prelude::*, DeleteResult};
use serde::Deserialize;

use crate::{
    account::add_to_account_credits_txn, apikey::add_to_sub_api_key_txn, begin_txn, commit_txn,
    utils::handle_sql_error,
};

use super::{get_freeze_credit, CreditType};

// TODO: give proxy a longer graceful period.
#[derive(Deserialize)]
pub struct Finalize {
    txid: u64,
    credit_type: CreditType,
    spend_amount: Decimal,
}

pub async fn finalize_transaction(
    State(db): State<DatabaseConnection>,
    Json(finalize): Json<Finalize>,
) -> Response {
    let txn = begin_txn!(db);

    let freeze_amount = match get_freeze_credit(&txn, finalize.txid).await {
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Ok(Some(freeze_amount)) => freeze_amount,
        Err(e) => {
            log::error!("error getting freeze credit: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    // the credits that are reverted back to the account.
    let return_amount = freeze_amount - finalize.spend_amount;
    let add_result = match finalize.credit_type {
        CreditType::Main(user_id) => {
            add_to_account_credits_txn(&txn, user_id, return_amount, -finalize.spend_amount)
                .await
                .map(|_| ())
        }
        CreditType::SubApiKey(api_key_id) => {
            add_to_sub_api_key_txn(&txn, &api_key_id, return_amount)
                .await
                .map(|_| ())
        }
    };
    if let Err(e) = add_result {
        return handle_sql_error(&e, StatusCode::BAD_REQUEST);
    }

    if let Err(e) = delete_pending_transaction(&txn, finalize.txid).await {
        log::error!("error deleting pending transaction: {e}");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    commit_txn!(txn);

    StatusCode::OK.into_response()
}

pub(crate) async fn delete_pending_transaction<C: ConnectionTrait>(
    txn: &C,
    txid: u64,
) -> Result<DeleteResult, DbErr> {
    PendingTransactions::delete_many()
        .filter(pending_transactions::Column::Id.eq(txid))
        .exec(txn)
        .await
}
