use axum::{extract::State, response::Response, Json};
use entity::{pending_transactions, prelude::PendingTransactions};
use sea_orm::{prelude::*, DeleteResult};
use serde::Deserialize;

use crate::{
    account::add_to_account_credits_txn,
    apikey::add_to_sub_api_key_txn,
    begin_txn, commit_txn,
    transactions::{create_transaction, ApiKeyInfo},
    utils::handle_sql_error,
};

use super::get_freeze_credit;

#[derive(Deserialize)]
pub struct Finalize {
    txid: u64,
    api_key_info: ApiKeyInfo,
    model: String,
    prompt_tokens: u32,
    completion_tokens: u32,
    data_usage: u32,
    token_cost: Decimal,
    data_cost: Decimal,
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

    let api_key_info = finalize.api_key_info;

    // the credits that are reverted back to the account.
    let total_spending = finalize.data_cost + finalize.token_cost;
    let return_amount = freeze_amount - total_spending;
    let deduct_acount = async {
        if api_key_info.is_sub_key {
            add_to_sub_api_key_txn(&txn, &api_key_info.key, return_amount)
                .await
                .map(|_| ())?;
            add_to_account_credits_txn(&txn, api_key_info.user_id, Decimal::ZERO, -total_spending)
                .await
                .map(|_| ())
        } else {
            add_to_account_credits_txn(&txn, api_key_info.user_id, return_amount, -total_spending)
                .await
                .map(|_| ())
        }
    };
    let add_result = deduct_acount.await;
    if let Err(e) = add_result {
        return handle_sql_error(&e, StatusCode::BAD_REQUEST);
    }

    if let Err(e) = create_transaction(
        &txn,
        api_key_info,
        finalize.model,
        finalize.prompt_tokens,
        finalize.completion_tokens,
        finalize.data_usage,
        finalize.token_cost,
        finalize.data_cost,
    )
    .await
    {
        log::error!("error creating transaction: {e}");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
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
