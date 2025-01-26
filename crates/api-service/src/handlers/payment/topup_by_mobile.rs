use axum::{
    extract::State,
    response::{IntoResponse, Response},
    Json,
};
use h5zhifu::{ResponseDataMobile, UnsignedRequest};
use hyper::StatusCode;
use rust_decimal::Decimal;
use serde::Serialize;
use uuid::Uuid;

use crate::{
    auth_middleware::UserId, AppState, PAYMENT_CALLBACK, PAYMENT_CONFIG,
    PAYMENT_CREATE_ORDER_MOBILE,
};

use super::{utils::CreateOrderInfo, TopupRequest, PAY_TYPE_WECHAT};

#[derive(Serialize)]
struct TopupAccountMobileResponse<'a> {
    order_id: &'a Uuid,
    topup_amount: &'a str,
    amount_cny_fen: u64,
    service_fee_rate: Decimal,
    jump_url: &'a str,
}

pub async fn topup_account_mobile(
    State(app): State<AppState>,
    UserId(user_id): UserId,
    Json(topup): Json<TopupRequest>,
) -> Result<Response, Response> {
    let pay_amount = app.query_pay_amount(user_id, &topup).await?;
    let order_id = app
        .create_pending_payment(user_id, &topup.as_usd_cent())
        .await?;
    let create_order_response = create_order_h5zhifu_mobile(
        &app,
        &CreateOrderInfo {
            pay_amount: &pay_amount,
            topup: &topup,
            order_id: &order_id,
        },
    )
    .await?;

    Ok((
        StatusCode::OK,
        Json(TopupAccountMobileResponse {
            order_id: &order_id,
            topup_amount: topup.as_str(),
            amount_cny_fen: pay_amount.amount_cny_fen,
            service_fee_rate: pay_amount.service_fee_rate,
            jump_url: &create_order_response.jump_url,
        }),
    )
        .into_response())
}

// utils

async fn create_order_h5zhifu_mobile(
    app: &AppState,
    info: &CreateOrderInfo<'_>,
) -> Result<ResponseDataMobile, Response> {
    match h5zhifu::create_order_mobile(
        &app.http_client,
        &PAYMENT_CREATE_ORDER_MOBILE,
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
