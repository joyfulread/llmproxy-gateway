use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse as _, Response},
    Json,
};
use entity::payment;
use sea_orm::{prelude::*, DatabaseConnection, Set};
use serde::{Deserialize, Serialize};
use sqlx::types::Decimal;
use uuid::Uuid;

use crate::{
    account::{get_account_txn, topup_account_txn},
    pending_payment::{delete_pending_payment_txn, get_pending_payment_txn},
    utils::{begin_txn, commit_txn, handle_sql_error},
};

#[derive(Deserialize)]
pub struct PayData {
    id: Uuid,
    data: String,
}

#[derive(Serialize)]
pub struct FinalizeResponse<'a> {
    email: &'a str,
    topup_amount: &'a Decimal,
    credit: &'a Decimal,
    total_credit: &'a Decimal,
}

pub async fn finalize_payment(
    State(db): State<DatabaseConnection>,
    Json(pay_data): Json<PayData>,
) -> Result<Response, Response> {
    let txn = begin_txn(&db).await?;

    let pending_payment = get_pending_payment_txn(&txn, &pay_data.id)
        .await
        .map_err(|ref e| {
            log::error!("failed to get pending payment: {e}");
            handle_sql_error(e, StatusCode::INTERNAL_SERVER_ERROR)
        })?;

    let usd_amount = pending_payment.topup_usd_cent / Decimal::new(100, 0);
    let user_id = pending_payment.user_id;

    topup_account_txn(&txn, user_id, usd_amount)
        .await
        .map_err(|ref e| {
            log::error!("failed to top up account (tx): {e}");
            handle_sql_error(e, StatusCode::INTERNAL_SERVER_ERROR)
        })?;

    create_payment_txn(
        &txn,
        &pay_data.id,
        user_id,
        pending_payment.topup_usd_cent,
        pay_data.data,
    )
    .await
    .map_err(|ref e| {
        log::error!("failed to create payment: {e}");
        handle_sql_error(e, StatusCode::INTERNAL_SERVER_ERROR)
    })?;

    delete_pending_payment_txn(&txn, &pay_data.id)
        .await
        .map_err(|ref e| {
            log::error!("failed to delete payment: {e}");
            handle_sql_error(e, StatusCode::INTERNAL_SERVER_ERROR)
        })?;

    let response = respond_with_user_info(&txn, user_id, usd_amount).await?;

    commit_txn(txn).await?;

    Ok(response)
}

async fn respond_with_user_info<C: ConnectionTrait>(
    txn: &C,
    user_id: i32,
    usd_amount: Decimal,
) -> Result<Response, Response> {
    let query_user = get_account_txn(txn, user_id as u32)
        .await
        .map_err(|ref e| {
            log::error!("failed get account: {e}");
            handle_sql_error(e, StatusCode::INTERNAL_SERVER_ERROR)
        })?;

    Ok((
        StatusCode::OK,
        Json(FinalizeResponse {
            email: &query_user.email,
            topup_amount: &usd_amount,
            credit: &query_user.credit,
            total_credit: &query_user.total_credit,
        }),
    )
        .into_response())
}

async fn create_payment_txn<C: ConnectionTrait>(
    txn: &C,
    pay_id: &Uuid,
    user_id: i32,
    topup_usd_cent: Decimal,
    data: String,
) -> Result<(), DbErr> {
    payment::ActiveModel {
        id: Set(pay_id.as_bytes().into()),
        user_id: Set(user_id),
        topup_usd_cent: Set(topup_usd_cent),
        data: Set(data),
        ..Default::default()
    }
    .insert(txn)
    .await
    .map(|_| ())
}
