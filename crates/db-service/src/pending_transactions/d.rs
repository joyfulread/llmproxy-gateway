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
    pending_transactions::get_pending_tx,
    transactions::{create_transaction, ApiKeyInfo},
    user_daily_usage::upsert_user_daily_usage_txn,
    utils::{begin_txn, commit_txn, handle_sql_error},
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
    pub txid: u64,
    pub api_key_info: ApiKeyInfo,
    pub model: String,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub data_usage: u32,
    pub token_cost: Decimal,
    pub data_cost: Decimal,
}

pub async fn finalize_transaction(
    State(db): State<DatabaseConnection>,
    Json(finalize): Json<Finalize>,
) -> Result<Response, Response> {
    let txn = begin_txn(&db).await?;

    let freeze_amount = get_freeze_credit_txn(&txn, &finalize).await?;

    let txid = finalize.txid;
    let user_id = finalize.api_key_info.user_id;

    deduct_account(&txn, freeze_amount, &finalize)
        .await
        .map_err(|ref e| {
            log::error!("failed to deduct account: {e}");
            handle_sql_error(e, StatusCode::INTERNAL_SERVER_ERROR)
        })?;

    upsert_user_daily_usage_txn(&db, user_id, finalize.token_cost, finalize.data_cost)
        .await
        .map_err(|ref e| {
            log::error!("failed to upsert user dialy usage: {e}");
            handle_sql_error(e, StatusCode::INTERNAL_SERVER_ERROR)
        })?;

    create_transaction(&txn, finalize).await.map_err(|e| {
        log::error!("error creating transaction: {e}");
        StatusCode::INTERNAL_SERVER_ERROR.into_response()
    })?;

    delete_pending_transaction(&txn, txid).await.map_err(|e| {
        log::error!("error deleting pending transaction: {e}");
        StatusCode::INTERNAL_SERVER_ERROR.into_response()
    })?;

    commit_txn(txn).await?;

    Ok(StatusCode::OK.into_response())
}

async fn deduct_account<C: ConnectionTrait>(
    txn: &C,
    freeze_amount: Decimal,
    finalize: &Finalize,
) -> Result<(), DbErr> {
    let total_spending = finalize.data_cost + finalize.token_cost;
    let api_key_info = &finalize.api_key_info;
    let freeze_return_amount = freeze_amount - total_spending;
    if api_key_info.is_sub_key {
        return_freeze_of_sub_key_credit(txn, api_key_info, total_spending, freeze_return_amount)
            .await
    } else {
        return_freeze_of_main_key_credit(
            txn,
            api_key_info.user_id,
            total_spending,
            freeze_return_amount,
        )
        .await
    }
}

async fn return_freeze_of_main_key_credit<C: ConnectionTrait>(
    txn: &C,
    user_id: u32,
    total_spending: Decimal,
    freeze_return_amount: Decimal,
) -> Result<(), DbErr> {
    // subtract from credit and total credit
    add_to_account_credits_txn(txn, user_id, freeze_return_amount, -total_spending).await?;
    Ok(())
}

async fn return_freeze_of_sub_key_credit<C: ConnectionTrait>(
    txn: &C,
    api_key_info: &ApiKeyInfo,
    total_spending: Decimal,
    freeze_return_amount: Decimal,
) -> Result<(), DbErr> {
    // subtract from sub key credit
    add_to_sub_api_key_txn(txn, &api_key_info.key, freeze_return_amount).await?;
    // subtract from total credit
    add_to_account_credits_txn(txn, api_key_info.user_id, Decimal::ZERO, -total_spending).await?;
    Ok(())
}

async fn get_freeze_credit_txn<C: ConnectionTrait>(
    txn: &C,
    finalize: &Finalize,
) -> Result<Decimal, Response> {
    match get_freeze_credit(txn, finalize.txid).await {
        Ok(None) => Err(StatusCode::NOT_FOUND.into_response()),
        Ok(Some(freeze_amount)) => Ok(freeze_amount),
        Err(e) => {
            log::error!("error getting freeze credit: {e}");
            Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
    }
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
