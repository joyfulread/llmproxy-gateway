use axum::{
    body::Bytes,
    extract::State,
    response::{IntoResponse, Response},
};
use endpoints::DB_FINALIZE_PAYMENT;
use h2c_client::utils::AxumHttpClient as _;
use h5zhifu::verify_notification_signature;
use http_body_util::BodyExt;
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
    email: String,
    topup_amount: Decimal,
    credit: Decimal,
    total_credit: Decimal,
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
        let Ok(finalize) = decode_finalize_response(rsp).await else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let _ = app
            .send_topup_email(
                &finalize.email,
                &finalize.topup_amount,
                &pay_id,
                &finalize.credit,
                &finalize.total_credit,
            )
            .await;
        (StatusCode::OK, "success").into_response()
    } else {
        rsp.status().into_response()
    }
}

async fn decode_finalize_response(finalize_rsp: Response) -> Result<FinalizeResponse, ()> {
    let Ok(db_bytes) = finalize_rsp.into_body().into_data_stream().collect().await else {
        log::error!("error reading json from finalize response");
        return Err(());
    };
    let Ok(rsp) = serde_json::from_slice(&db_bytes.to_bytes()) else {
        log::error!("error decoding json from finalize response");
        return Err(());
    };
    Ok(rsp)
}
