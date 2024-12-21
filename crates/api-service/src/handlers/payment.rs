use axum::{
    body::Bytes,
    extract::State,
    http::HeaderValue,
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, Utc};
use endpoints::{
    DB_CREATE_PENDING_PAYMENT, DB_FINALIZE_PAYMENT, DB_GET_ACCUMULATED_TOPUP, DB_GET_PAYMENT,
    DB_GET_PAYMENT_BY_ID,
};
use h2c_client::utils::AxumHttpClient as _;
use h5zhifu::{verify_notification_signature, UnsignedRequest};
use http_body_util::BodyExt;
use hyper::{Method, StatusCode};
use image::{codecs::png, Luma};
use qrcode::QrCode;
use rust_decimal::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    auth_middleware::UserId, AppState, PAYMENT_CALLBACK, PAYMENT_CONFIG, PAYMENT_CREATE_ORDER,
};

const DEFAULT_LIMIT: u64 = 32;

pub const ORDER_ID_HEADER: &str = "X-ORDER-ID";
pub const TOPUP_AMOUNT_HEADER: &str = "X-TOPUP-AMOUNT";
pub const AMOUNT_CNY_FEN_HEADER: &str = "X-AMOUNT-CNY-FEN";
pub const SERVICE_FEE_RATE_HEADER: &str = "X-SERVICE-FEE-RATE";

pub async fn topup_account(
    State(app): State<AppState>,
    UserId(user_id): UserId,
    Json(topup): Json<TopupRequest>,
) -> Response {
    let pay_amount = match query_pay_amount(&app, user_id, &topup).await {
        Ok(pay_amount) => pay_amount,
        Err(err) => return err,
    };

    const PAY_TYPE: &str = "wechat";
    let order_id = uuid::Uuid::now_v7();
    if let Err(rsp) = create_pending_payment(
        &app,
        CreatePendingPayment {
            id: &order_id,
            user_id,
            topup_usd_cent: topup.as_usd_cent(),
        },
    )
    .await
    {
        return rsp;
    }
    let create_order_response = match h5zhifu::create_order(
        &app.http_client,
        &PAYMENT_CREATE_ORDER,
        UnsignedRequest {
            amount: pay_amount.amount_cny_fen,
            app_id: PAYMENT_CONFIG.h5_zhifu.app_id,
            description: topup.as_str(),
            notify_url: &PAYMENT_CALLBACK,
            out_trade_no: &order_id.to_string(),
            pay_type: PAY_TYPE,
        },
        &PAYMENT_CONFIG.h5_zhifu.app_secret,
    )
    .await
    {
        Ok(Some(rsp)) => rsp,
        Ok(None) => {
            // has already logged
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        Err(err) => {
            log::error!("error creating order {}", err);
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    let qrcode_png = match get_payment_qrcode_png(&create_order_response.code_url) {
        Err(e) => {
            log::error!("error creating qrcode: {}", e);
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        Ok(code) => code,
    };

    // prepare response (add headers)
    let mut response = (StatusCode::OK, qrcode_png).into_response();
    let headers_mut = response.headers_mut();
    let Ok(order_id_header) = HeaderValue::from_maybe_shared(order_id.to_string()) else {
        log::error!("failed to init order_id header");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    headers_mut.append(ORDER_ID_HEADER, order_id_header);
    let Ok(topup_header) = HeaderValue::from_str(topup.as_str()) else {
        log::error!("failed to init topup header");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    headers_mut.append(TOPUP_AMOUNT_HEADER, topup_header);
    let Ok(amount_cny_fen_header) =
        HeaderValue::from_maybe_shared(pay_amount.amount_cny_fen.to_string())
    else {
        log::error!("failed to init amount_cny_fen header");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    headers_mut.append(AMOUNT_CNY_FEN_HEADER, amount_cny_fen_header);
    let Ok(service_fee_rate_header) =
        HeaderValue::from_maybe_shared(pay_amount.service_fee_rate.to_string())
    else {
        log::error!("failed to init service_fee_rate header");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    headers_mut.append(SERVICE_FEE_RATE_HEADER, service_fee_rate_header);

    response
}

struct PayAmount {
    amount_cny_fen: u64,
    service_fee_rate: Decimal,
}

// TODO: make this a separate API, to test for mobile payment.
async fn query_pay_amount(
    app: &AppState,
    user_id: u32,
    topup: &TopupRequest,
) -> Result<PayAmount, Response> {
    let accu_topup = match get_accumulated_topup(&app, user_id).await {
        Ok(at) => at,
        Err(rsp) => return Err(rsp),
    };
    let cny_fen = app.exch_rate.usd_cent_to_rmb_fen(topup.as_usd_cent());
    let Some(service_fee_rate) = app.service_fee_policy.get_policy(&accu_topup) else {
        log::error!("failed to get service fee policy");
        return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
    };
    let Some(amount_cny_fen) = (cny_fen * service_fee_rate).ceil().to_u64() else {
        log::error!("failed to calculate CNY fen amount, overflow");
        return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
    };
    Ok(PayAmount {
        amount_cny_fen,
        service_fee_rate,
    })
}

#[derive(Serialize)]
pub struct PayData {
    id: Uuid,
    data: String,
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

#[derive(Serialize, Debug)]
pub enum PaymentData<'a> {
    H5ZhifuNotificationV1(&'a h5zhifu::Notification<'a>),
}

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

#[derive(Deserialize, Serialize, Debug, PartialEq, Eq)]
pub enum TopupRequest {
    Usd1,
    Usd2,
    Usd5,
    Usd10,
    Usd20,
    Usd50,
    Usd100,
}

impl TopupRequest {
    fn as_usd_cent(&self) -> Decimal {
        match self {
            Self::Usd1 => Decimal::new(100, 0),
            Self::Usd2 => Decimal::new(200, 0),
            Self::Usd5 => Decimal::new(500, 0),
            Self::Usd10 => Decimal::new(1000, 0),
            Self::Usd20 => Decimal::new(2000, 0),
            Self::Usd50 => Decimal::new(5000, 0),
            Self::Usd100 => Decimal::new(10000, 0),
        }
    }

    fn as_str(&self) -> &str {
        match self {
            Self::Usd1 => "$1",
            Self::Usd2 => "$2",
            Self::Usd5 => "$5",
            Self::Usd10 => "$10",
            Self::Usd20 => "$20",
            Self::Usd50 => "$50",
            Self::Usd100 => "$100",
        }
    }
}

#[derive(Serialize)]
pub struct CreatePendingPayment<'a> {
    id: &'a uuid::Uuid,
    user_id: u32,
    topup_usd_cent: Decimal,
}

async fn create_pending_payment(
    app: &AppState,
    create: CreatePendingPayment<'_>,
) -> Result<(), Response> {
    let rsp = app
        .db_client
        .request_json(Method::POST, &DB_CREATE_PENDING_PAYMENT, &create)
        .await;
    if !rsp.status().is_success() {
        return Err(rsp);
    }
    Ok(())
}

async fn get_accumulated_topup(app: &AppState, user_id: u32) -> Result<Decimal, Response> {
    let rsp = app
        .db_client
        .request_bytes(
            Method::GET,
            &DB_GET_ACCUMULATED_TOPUP,
            Bytes::copy_from_slice(&user_id.to_be_bytes()),
        )
        .await;
    if !rsp.status().is_success() {
        return Err(rsp);
    }
    let Ok(bytes) = rsp.into_body().collect().await.map(|c| c.to_bytes()) else {
        return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
    };
    let Ok(accu_topup) = serde_json::from_slice(&bytes) else {
        log::error!("failed to decode accumulated topup");
        return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
    };
    Ok(accu_topup)
}

fn get_payment_qrcode_png(data: &str) -> Result<Vec<u8>, &str> {
    const INIT_ALLOC: usize = 1024;
    const QRCODE_VERSION: qrcode::Version = qrcode::Version::Normal(3);
    let mut buffer = Vec::with_capacity(INIT_ALLOC);
    let Ok(qrcode) = QrCode::with_version(data, QRCODE_VERSION, qrcode::EcLevel::M) else {
        return Err("failed to create new QrCode");
    };
    let image = qrcode.render::<Luma<u8>>().build();
    if image
        .write_with_encoder(png::PngEncoder::new_with_quality(
            &mut buffer,
            png::CompressionType::Best,
            png::FilterType::NoFilter,
        ))
        .is_err()
    {
        return Err("failed to render new QrCode");
    }
    Ok(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_topup_request_deserialization() {
        let json_values = vec![
            (r#""Usd1""#, TopupRequest::Usd1),
            (r#""Usd2""#, TopupRequest::Usd2),
            (r#""Usd5""#, TopupRequest::Usd5),
            (r#""Usd10""#, TopupRequest::Usd10),
            (r#""Usd20""#, TopupRequest::Usd20),
            (r#""Usd50""#, TopupRequest::Usd50),
            (r#""Usd100""#, TopupRequest::Usd100),
        ];

        for (json_str, expected_variant) in json_values {
            let deserialized: TopupRequest =
                serde_json::from_str(json_str).expect("Deserialization failed");
            assert_eq!(
                deserialized, expected_variant,
                "Deserialization did not yield the expected variant for input: {}",
                json_str
            );
        }
    }
}
