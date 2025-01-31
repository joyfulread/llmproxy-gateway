use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use entity::{payment, prelude::Payment};
use sea_orm::{prelude::*, QueryOrder as _, QuerySelect as _};
use serde::{Deserialize, Serialize};

use crate::utils::handle_sql_error;

const MAX_LIMIT: u64 = 32;

#[derive(Deserialize)]
pub struct ListPayment {
    user_id: u32,
    date_start_inclusive: Option<DateTimeUtc>,
    date_end_inclusive: Option<DateTimeUtc>,
    id_less_than: Option<Uuid>,
    limit: u64,
}

#[derive(Serialize)]
struct PaymentResponse {
    pub created_at: DateTimeUtc,
    pub id: Uuid,
    pub topup_usd_cent: Decimal,
    pub cny_fen: u32,
}

#[derive(Deserialize, Debug)]
pub enum PaymentData<'a> {
    #[serde(borrow)]
    H5ZhifuNotificationV1(h5zhifu::Notification<'a>),
}

impl PaymentData<'_> {
    fn cny_fen(&self) -> u32 {
        match self {
            PaymentData::H5ZhifuNotificationV1(data) => data.amount as u32,
        }
    }
}

pub async fn get_payment(
    State(db): State<DatabaseConnection>,
    Json(list_payment): Json<ListPayment>,
) -> Result<Response, Response> {
    let payments = find_payment_txn(&db, list_payment).await.map_err(|ref e| {
        log::error!("failed find payment: {e}");
        handle_sql_error(e, StatusCode::INTERNAL_SERVER_ERROR)
    })?;
    let payments_response = build_payment_response(payments)?;
    Ok((StatusCode::OK, Json(payments_response)).into_response())
}

fn build_payment_response(payments: Vec<payment::Model>) -> Result<Vec<PaymentResponse>, Response> {
    let mut payments_response = Vec::with_capacity(payments.len());
    for payment in payments {
        let notification_data: PaymentData = serde_json::from_str(&payment.data).map_err(|e| {
            log::error!("Failed to parse payment data: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        })?;
        let pay_id = Uuid::from_slice(&payment.id).map_err(|e| {
            log::error!("Failed to parse payment id: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        })?;
        payments_response.push(PaymentResponse {
            created_at: payment.created_at,
            id: pay_id,
            topup_usd_cent: payment.topup_usd_cent,
            cny_fen: notification_data.cny_fen(),
        })
    }
    Ok(payments_response)
}

#[derive(Deserialize)]
pub struct GetPaymentByIdReq {
    user_id: u32,
    id: Uuid,
}

pub async fn get_payment_by_id(
    State(db): State<DatabaseConnection>,
    Json(by_id): Json<GetPaymentByIdReq>,
) -> Result<Response, Response> {
    let payment = find_payment_by_id_txn(&db, by_id.id, by_id.user_id)
        .await
        .map_err(|ref e| {
            log::debug!("failed find payment by id: {e}");
            handle_sql_error(e, StatusCode::INTERNAL_SERVER_ERROR)
        })?;
    let notification_data = decode_payment_notification_data(&payment.data)?;
    Ok((
        StatusCode::OK,
        Json(PaymentResponse {
            created_at: payment.created_at,
            id: by_id.id,
            topup_usd_cent: payment.topup_usd_cent,
            cny_fen: notification_data.cny_fen(),
        }),
    )
        .into_response())
}

fn decode_payment_notification_data(payment_data: &str) -> Result<PaymentData, Response> {
    let notification_data: PaymentData = match serde_json::from_str(payment_data) {
        Ok(data) => data,
        Err(error) => {
            log::error!("Failed to parse payment data: {}", error);
            return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
        }
    };
    Ok(notification_data)
}

async fn find_payment_txn<C: ConnectionTrait>(
    txn: &C,
    list_payment: ListPayment,
) -> Result<Vec<payment::Model>, DbErr> {
    let mut query_filter =
        Payment::find().filter(payment::Column::UserId.eq(list_payment.user_id as i32));

    if let Some(date_start) = list_payment.date_start_inclusive {
        query_filter = query_filter.filter(payment::Column::CreatedAt.gte(date_start));
    }

    if let Some(date_end) = list_payment.date_end_inclusive {
        query_filter = query_filter.filter(payment::Column::CreatedAt.lte(date_end));
    }

    if let Some(id_less_than) = list_payment.id_less_than {
        query_filter = query_filter.filter(payment::Column::Id.lt(id_less_than));
    }

    query_filter
        .order_by_desc(payment::Column::Id)
        .limit(list_payment.limit.min(MAX_LIMIT))
        .all(txn)
        .await
}

async fn find_payment_by_id_txn<C: ConnectionTrait>(
    txn: &C,
    payment_id: Uuid,
    user_id: u32,
) -> Result<payment::Model, DbErr> {
    Payment::find()
        .filter(payment::Column::Id.eq(payment_id))
        .filter(payment::Column::UserId.eq(user_id))
        .one(txn)
        .await?
        .map_or_else(
            || Err(DbErr::RecordNotFound("payment not found by id".into())),
            Ok,
        )
}
