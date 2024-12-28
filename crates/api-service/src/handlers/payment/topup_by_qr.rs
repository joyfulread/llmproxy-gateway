use axum::{
    extract::State,
    http::HeaderValue,
    response::{IntoResponse, Response},
    Json,
};
use h5zhifu::UnsignedRequest;
use hyper::{HeaderMap, StatusCode};
use image::{codecs::png, Luma};
use qrcode::QrCode;
use uuid::Uuid;

use crate::{
    auth_middleware::UserId,
    handlers::{
        payment::{create_pending_payment, query_price::query_pay_amount},
        CreatePendingPayment,
    },
    AppState, PAYMENT_CALLBACK, PAYMENT_CONFIG, PAYMENT_CREATE_ORDER,
};

use super::{query_price::PayAmount, TopupRequest};

pub const ORDER_ID_HEADER: &str = "X-ORDER-ID";
pub const TOPUP_AMOUNT_HEADER: &str = "X-TOPUP-AMOUNT";
pub const AMOUNT_CNY_FEN_HEADER: &str = "X-AMOUNT-CNY-FEN";
pub const SERVICE_FEE_RATE_HEADER: &str = "X-SERVICE-FEE-RATE";

pub async fn topup_account_qr(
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
    if let Err(rsp) = append_headers(response.headers_mut(), &order_id, &topup, &pay_amount) {
        return rsp;
    }

    response
}

fn append_headers(
    headers_mut: &mut HeaderMap,
    order_id: &Uuid,
    topup: &TopupRequest,
    pay_amount: &PayAmount,
) -> Result<(), Response> {
    append_string_header(headers_mut, ORDER_ID_HEADER, order_id.to_string())?;
    append_str_header(headers_mut, TOPUP_AMOUNT_HEADER, topup.as_str())?;
    append_string_header(
        headers_mut,
        AMOUNT_CNY_FEN_HEADER,
        pay_amount.amount_cny_fen.to_string(),
    )?;
    append_string_header(
        headers_mut,
        SERVICE_FEE_RATE_HEADER,
        pay_amount.service_fee_rate.to_string(),
    )?;
    Ok(())
}

fn append_str_header(
    headers_mut: &mut HeaderMap,
    header: &'static str,
    value: &'static str,
) -> Result<(), Response> {
    let Ok(header_value) = HeaderValue::from_str(value) else {
        log::error!("failed insert header");
        return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
    };
    headers_mut.append(header, header_value);
    Ok(())
}

fn append_string_header(
    headers_mut: &mut HeaderMap,
    header: &'static str,
    value: String,
) -> Result<(), Response> {
    let Ok(header_value) = HeaderValue::from_maybe_shared(value) else {
        log::error!("failed insert header");
        return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
    };
    headers_mut.append(header, header_value);
    Ok(())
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
