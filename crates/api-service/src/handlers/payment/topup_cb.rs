use axum::{
    body::Bytes,
    extract::State,
    response::{IntoResponse, Response},
};
use endpoints::DB_FINALIZE_PAYMENT;
use h2c_client::{parse_json_rsp, utils::AxumHttpClient as _};
use h5zhifu::{verify_notification_signature, Notification};
use hyper::{Method, StatusCode};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{AppState, PAYMENT_CONFIG};

#[derive(Serialize)]
pub struct PayData {
    id: Uuid,
    data: String,
}

#[derive(Deserialize)]
pub struct FinalizeResponse {
    pub email: String,
    pub topup_amount: Decimal,
    pub credit: Decimal,
    pub total_credit: Decimal,
}

/// This is used for serializing complete topup data in DB.
#[derive(Serialize, Debug)]
pub enum PaymentData<'a> {
    H5ZhifuNotificationV1(&'a h5zhifu::Notification<'a>),
}

// handlers

pub async fn topup_account_cb(
    State(app): State<AppState>,
    body: Bytes,
) -> Result<Response, Response> {
    let notification = verify_notification_signature(&body, &PAYMENT_CONFIG.h5_zhifu.app_secret)?;
    let payment_data = get_payment_data_str(&notification)?;
    let pay_id = get_pay_id(&notification)?;
    let finalize = finalize_payment_db(&app, pay_id, payment_data).await?;
    let _ = app.send_topup_email(&pay_id, &finalize).await;
    Ok((StatusCode::OK, "success").into_response())
}

// utils

async fn finalize_payment_db(
    app: &AppState,
    pay_id: Uuid,
    payment_data: String,
) -> Result<FinalizeResponse, Response> {
    let rsp = app
        .db_client
        .request_json(
            Method::POST,
            &DB_FINALIZE_PAYMENT,
            &PayData {
                id: pay_id,
                data: payment_data,
            },
        )
        .await;
    if rsp.status().is_success() {
        let finalize = parse_json_rsp(rsp.into_body()).await?;
        Ok(finalize)
    } else {
        Err(rsp.status().into_response())
    }
}

fn get_payment_data_str(notification: &Notification<'_>) -> Result<String, Response> {
    let payment_data =
        match serde_json::to_string(&PaymentData::H5ZhifuNotificationV1(notification)) {
            Ok(payment_data) => payment_data,
            Err(error) => {
                log::error!("failed to serialize payment data: {}", error);
                return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
            }
        };
    Ok(payment_data)
}

fn get_pay_id(notification: &Notification<'_>) -> Result<Uuid, Response> {
    let pay_id = match Uuid::parse_str(notification.out_trade_no) {
        Ok(pay_id) => pay_id,
        Err(error) => {
            log::error!("failed to parse pay_id: {}", error);
            return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
        }
    };
    Ok(pay_id)
}
