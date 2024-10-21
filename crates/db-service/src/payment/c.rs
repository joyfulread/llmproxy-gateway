use axum::{extract::State, response::Response, Json};
use entity::payment;
use sea_orm::{prelude::*, DatabaseConnection, Set};
use serde::Deserialize;
use sqlx::types::Decimal;
use uuid::Uuid;

use crate::{
    account::{get_accumulated_topup_txn, topup_account_txn},
    begin_txn, commit_txn,
    pending_payment::{delete_pending_payment_txn, get_pending_payment_txn},
    utils::handle_sql_error,
    KEY_LIMIT_POLICY,
};

#[derive(Deserialize)]
pub struct PayData {
    id: Uuid,
    data: String,
}

pub async fn finalize_payment(
    State(db): State<DatabaseConnection>,
    Json(pay_data): Json<PayData>,
) -> Response {
    let txn = begin_txn!(db);

    let pending_payment = match get_pending_payment_txn(&txn, &pay_data.id).await {
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Ok(Some(pending_payment)) => pending_payment,
        Err(ref db_err) => return handle_sql_error(db_err, StatusCode::INTERNAL_SERVER_ERROR),
    };

    let key_limit = {
        let accumulated_topup = match get_accumulated_topup_txn(&txn, pending_payment.user_id).await
        {
            Ok(None) => return StatusCode::NOT_FOUND.into_response(),
            Ok(Some(accumulated_topup)) => accumulated_topup,
            Err(ref db_err) => return handle_sql_error(db_err, StatusCode::INTERNAL_SERVER_ERROR),
        };

        let Some(key_limit) = KEY_LIMIT_POLICY.get_policy(&accumulated_topup) else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        key_limit.get()
    };

    let amount = pending_payment.topup_usd_cent / Decimal::new(100, 0);

    if let Err(ref db_err) =
        topup_account_txn(&txn, pending_payment.user_id, amount, key_limit).await
    {
        return handle_sql_error(db_err, StatusCode::INTERNAL_SERVER_ERROR);
    }

    println!("prior to create_payment_txn");

    if let Err(ref db_err) = create_payment_txn(
        &txn,
        &pay_data.id,
        pending_payment.user_id,
        pending_payment.topup_usd_cent,
        pay_data.data,
    )
    .await
    {
        return handle_sql_error(db_err, StatusCode::INTERNAL_SERVER_ERROR);
    }

    println!("post create_payment_txn");

    if let Err(ref db_err) = delete_pending_payment_txn(&txn, &pay_data.id).await {
        return handle_sql_error(db_err, StatusCode::INTERNAL_SERVER_ERROR);
    }

    commit_txn!(txn);

    (StatusCode::OK, "success").into_response()
}

async fn create_payment_txn<C: ConnectionTrait>(
    txn: &C,
    pay_id: &Uuid,
    user_id: i32,
    topup_usd_cent: Decimal,
    data: String,
) -> Result<(), DbErr> {
    println!("id len: {}", pay_id.as_bytes().len());
    println!("user_id: {}", user_id);
    println!("topup_usd_cent: {}", topup_usd_cent);
    println!("data: {}", data);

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
