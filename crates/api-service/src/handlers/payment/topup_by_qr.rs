use axum::{
    extract::State,
    http::HeaderValue,
    response::{IntoResponse, Response},
    Json,
};
use h5zhifu::{ResponseData, UnsignedRequest};
use hyper::{HeaderMap, StatusCode};
use image::{codecs::png, Luma};
use qrcode::QrCode;

use crate::{
    auth_middleware::UserId, AppState, PAYMENT_CALLBACK, PAYMENT_CONFIG, PAYMENT_CREATE_ORDER,
};

use super::{utils::CreateOrderInfo, TopupRequest, PAY_TYPE_WECHAT};

pub const ORDER_ID_HEADER: &str = "X-ORDER-ID";
pub const TOPUP_AMOUNT_HEADER: &str = "X-TOPUP-AMOUNT";
pub const AMOUNT_CNY_FEN_HEADER: &str = "X-AMOUNT-CNY-FEN";
pub const SERVICE_FEE_RATE_HEADER: &str = "X-SERVICE-FEE-RATE";

// handlers

pub async fn topup_account_qr(
    State(app): State<AppState>,
    UserId(user_id): UserId,
    Json(topup): Json<TopupRequest>,
) -> Result<Response, Response> {
    let pay_amount = app.query_pay_amount(user_id, &topup).await?;
    let order_id = app
        .create_pending_payment(user_id, &topup.as_usd_cent())
        .await?;
    let info = CreateOrderInfo {
        pay_amount: &pay_amount,
        topup: &topup,
        order_id: &order_id,
    };
    let create_order_response = create_order_h5zhifu(&app, &info).await?;
    let qrcode_png = gen_payment_qrcode_png(&create_order_response.code_url)?;

    let mut response = (StatusCode::OK, qrcode_png).into_response();
    append_info_headers(response.headers_mut(), &info)?;
    Ok(response)
}

// utils

async fn create_order_h5zhifu(
    app: &AppState,
    info: &CreateOrderInfo<'_>,
) -> Result<ResponseData, Response> {
    match h5zhifu::create_order(
        &app.http_client,
        &PAYMENT_CREATE_ORDER,
        UnsignedRequest {
            amount: info.pay_amount.amount_cny_fen,
            app_id: PAYMENT_CONFIG.h5_zhifu.app_id,
            description: info.topup.as_str(),
            notify_url: &PAYMENT_CALLBACK,
            out_trade_no: &info.order_id.to_string(),
            pay_type: PAY_TYPE_WECHAT,
        },
        &PAYMENT_CONFIG.h5_zhifu.app_secret,
    )
    .await
    {
        Ok(Some(rsp)) => Ok(rsp),
        Ok(None) => {
            log::error!("error creating order got None data");
            Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        Err(err) => {
            log::error!("error creating order {}", err);
            Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
    }
}

fn append_info_headers(
    headers_mut: &mut HeaderMap,
    info: &CreateOrderInfo<'_>,
) -> Result<(), Response> {
    append_string_header(headers_mut, ORDER_ID_HEADER, info.order_id.to_string())?;
    append_str_header(headers_mut, TOPUP_AMOUNT_HEADER, info.topup.as_str())?;
    append_string_header(
        headers_mut,
        AMOUNT_CNY_FEN_HEADER,
        info.pay_amount.amount_cny_fen.to_string(),
    )?;
    append_string_header(
        headers_mut,
        SERVICE_FEE_RATE_HEADER,
        info.pay_amount.service_fee_rate.to_string(),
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

fn gen_payment_qrcode_png(data: &str) -> Result<Vec<u8>, Response> {
    const INIT_ALLOC: usize = 1024;
    const QRCODE_VERSION: qrcode::Version = qrcode::Version::Normal(3);
    let mut buffer = Vec::with_capacity(INIT_ALLOC);
    let Ok(qrcode) = QrCode::with_version(data, QRCODE_VERSION, qrcode::EcLevel::M) else {
        log::error!("error creating qrcode: failed to create new QrCode");
        return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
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
        log::error!("error creating qrcode: failed to render new QrCode");
        return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
    }
    Ok(buffer)
}
