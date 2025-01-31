use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use entity::pending_payment;
use sea_orm::{prelude::*, Set};
use serde::Deserialize;

use crate::utils::handle_sql_error;

#[derive(Deserialize)]
pub struct CreatePendingPayment {
    id: uuid::Uuid,
    user_id: u32,
    topup_usd_cent: Decimal,
}

pub async fn create_pending_payment(
    State(db): State<DatabaseConnection>,
    Json(create): Json<CreatePendingPayment>,
) -> Result<Response, Response> {
    create_pending_payment_txn(&db, create)
        .await
        .map_err(|ref e| {
            log::error!("failed to create pending payment: {e}");
            handle_sql_error(e, StatusCode::INTERNAL_SERVER_ERROR)
        })?;
    Ok(StatusCode::CREATED.into_response())
}

async fn create_pending_payment_txn<C: ConnectionTrait>(
    txn: &C,
    create: CreatePendingPayment,
) -> Result<pending_payment::Model, DbErr> {
    pending_payment::ActiveModel {
        id: Set(create.id.as_bytes().into()),
        user_id: Set(create.user_id as i32),
        topup_usd_cent: Set(create.topup_usd_cent),
        ..Default::default()
    }
    .insert(txn)
    .await
}
