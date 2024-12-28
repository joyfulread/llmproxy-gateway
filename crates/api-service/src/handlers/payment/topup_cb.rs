use axum::{
    body::Bytes,
    extract::State,
    response::{IntoResponse, Response},
};
use endpoints::DB_FINALIZE_PAYMENT;
use h2c_client::utils::AxumHttpClient as _;
use h5zhifu::verify_notification_signature;
use hyper::{Method, StatusCode};
use serde::Serialize;
use uuid::Uuid;

use crate::{AppState, PAYMENT_CONFIG};

#[derive(Serialize)]
pub struct PayData {
    id: Uuid,
    data: String,
}

#[derive(Serialize, Debug)]
pub enum PaymentData<'a> {
    H5ZhifuNotificationV1(&'a h5zhifu::Notification<'a>),
}

pub async fn topup_account_cb(State(app): State<AppState>, body: Bytes) -> Response {
    let notification =
        match verify_notification_signature(&body, &PAYMENT_CONFIG.h5_zhifu.app_secret) {
            Ok(notification) => notification,
            Err(rsp) => return rsp,
        };

    let payment_data =
        match serde_json::to_string(&PaymentData::H5ZhifuNotificationV1(&notification)) {
            Ok(payment_data) => payment_data,
            Err(error) => {
                log::error!("failed to serialize payment data: {}", error);
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        };

    let pay_id = match Uuid::parse_str(notification.out_trade_no) {
        Ok(pay_id) => pay_id,
        Err(error) => {
            log::error!("failed to parse pay_id: {}", error);
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    app.db_client
        .request_json(
            Method::POST,
            &DB_FINALIZE_PAYMENT,
            &PayData {
                id: pay_id,
                data: payment_data,
            },
        )
        .await
}
