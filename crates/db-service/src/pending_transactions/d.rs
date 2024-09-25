use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use entity::{pending_transactions, prelude::PendingTransactions};
use sea_orm::{prelude::*, DeleteResult, TransactionTrait};
use serde::Deserialize;

use crate::{
    account::add_to_account_credits_txn,
    apikey::{add_to_sub_api_key_txn, ApiKeyId},
    begin_txn, commit_txn,
    pending_transactions::get_pending_tx,
    transactions::{create_transaction, ApiKeyInfo},
    user_daily_usage::upsert_user_daily_usage_txn,
    utils::handle_sql_error,
};

use super::{get_all_txid_older_than, get_freeze_credit};

#[derive(Deserialize)]
pub struct Refund {
    txid: u64,
}

pub async fn refund_pending_transaction(
    State(db): State<DatabaseConnection>,
    Json(refund): Json<Refund>,
) -> Response {
    match refund_pending_transaction_internal(&db, refund.txid).await {
        Ok(found) => {
            if found {
                StatusCode::OK.into_response()
            } else {
                StatusCode::NOT_FOUND.into_response()
            }
        }
        Err(e) => {
            log::error!("error refunding pending transaction: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

pub(crate) async fn refund_pending_transaction_internal(
    db: &DatabaseConnection,
    txid: u64,
) -> Result<bool, DbErr> {
    let txn = db.begin().await?;

    let (freeze_amount, user_id, api_key_id) = match get_pending_tx(&txn, txid).await {
        Ok(None) => return Ok(false),
        Ok(Some(pending_tx)) => pending_tx,
        Err(e) => {
            log::error!("error getting pending tx: {e}");
            return Err(e);
        }
    };

    let Ok(api_key_id): Result<ApiKeyId, _> = api_key_id.try_into() else {
        return Err(DbErr::Custom("error converting api key id".into()));
    };

    // the credits that are reverted back to the account.
    let return_amount = freeze_amount;
    if auth::api_key::is_sub_key(&api_key_id) {
        add_to_sub_api_key_txn(&txn, &api_key_id, return_amount).await?;
    } else {
        add_to_account_credits_txn(&txn, user_id as u32, return_amount, Decimal::ZERO).await?;
    }
    delete_pending_transaction(&txn, txid).await?;
    txn.commit().await?;

    Ok(true)
}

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
            // subtract from sub key credit
            add_to_sub_api_key_txn(&txn, &api_key_info.key, return_amount)
                .await
                .map(|_| ())?;
            // subtract from total credit
            add_to_account_credits_txn(&txn, api_key_info.user_id, Decimal::ZERO, -total_spending)
                .await
                .map(|_| ())
        } else {
            // subtract from credit and total credit
            add_to_account_credits_txn(&txn, api_key_info.user_id, return_amount, -total_spending)
                .await
                .map(|_| ())
        }
    };
    let add_result = deduct_acount.await;
    if let Err(e) = add_result {
        return handle_sql_error(&e, StatusCode::BAD_REQUEST);
    }

    if let Err(e) = upsert_user_daily_usage_txn(
        &db,
        api_key_info.user_id,
        finalize.token_cost,
        finalize.data_cost,
    )
    .await
    {
        log::error!("error updating daily usage: {e}");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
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

pub async fn clean_pending_tx_older_than(
    db: &DatabaseConnection,
    older_than: chrono::Duration,
) -> Result<(), DbErr> {
    let old_txids = get_all_txid_older_than(db, older_than).await?;
    let mut cleaned = 0;
    for txid in old_txids {
        if let Err(e) = refund_pending_transaction_internal(db, txid).await {
            log::error!("error refunding pending transaction: {e}");
        } else {
            cleaned += 1;
        }
    }
    log::info!("cleaned {cleaned} pending transactions older than {older_than}");
    Ok(())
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
