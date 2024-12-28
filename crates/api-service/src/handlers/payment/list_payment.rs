use axum::{extract::State, response::Response, Json};
use chrono::{DateTime, Utc};
use endpoints::{DB_GET_PAYMENT, DB_GET_PAYMENT_BY_ID};
use h2c_client::utils::AxumHttpClient as _;
use hyper::Method;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{auth_middleware::UserId, AppState};

const DEFAULT_LIMIT: u64 = 32;

#[derive(Deserialize)]
pub struct ListPayment {
    id: Option<Uuid>,
    date_start_inclusive: Option<DateTime<Utc>>,
    date_end_inclusive: Option<DateTime<Utc>>,
    id_less_than: Option<Uuid>,
    limit: Option<u64>,
}

#[derive(Serialize)]
pub struct ListPaymentReq {
    user_id: u32,
    date_start_inclusive: Option<DateTime<Utc>>,
    date_end_inclusive: Option<DateTime<Utc>>,
    id_less_than: Option<Uuid>,
    limit: u64,
}

#[derive(Serialize)]
pub struct GetPaymentByIdReq {
    user_id: u32,
    id: Uuid,
}

pub async fn list_payment(
    State(app): State<AppState>,
    UserId(user_id): UserId,
    Json(list_payment): Json<ListPayment>,
) -> Response {
    if let Some(id) = list_payment.id {
        app.db_client
            .request_json(
                Method::GET,
                &DB_GET_PAYMENT_BY_ID,
                &GetPaymentByIdReq { user_id, id },
            )
            .await
    } else {
        app.db_client
            .request_json(
                Method::GET,
                &DB_GET_PAYMENT,
                &ListPaymentReq {
                    user_id,
                    date_start_inclusive: list_payment.date_start_inclusive,
                    date_end_inclusive: list_payment.date_end_inclusive,
                    id_less_than: list_payment.id_less_than,
                    limit: list_payment.limit.unwrap_or(DEFAULT_LIMIT),
                },
            )
            .await
    }
}
