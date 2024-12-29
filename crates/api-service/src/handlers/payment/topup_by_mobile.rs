use axum::{
    extract::State,
    response::{IntoResponse, Response},
    Json,
};
use h5zhifu::UnsignedRequest;
use hyper::{header::LOCATION, StatusCode};
use rust_decimal::Decimal;
use serde::Serialize;
use uuid::Uuid;

use crate::{
    auth_middleware::UserId,
    handlers::{
        payment::{create_pending_payment, query_price::query_pay_amount},
        CreatePendingPayment,
    },
    AppState, PAYMENT_CALLBACK, PAYMENT_CONFIG, PAYMENT_CREATE_ORDER,
};

use super::TopupRequest;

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
    let create_order_response = match h5zhifu::create_order_mobile(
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

    // get redirect url
    let Ok(redirect_rsp) = app
        .http_client
        .get(create_order_response.jump_url)
        .send()
        .await
    else {
        log::error!("failed to get redirect url");
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let Some(redirected_url) = redirect_rsp.headers().get(LOCATION) else {
        log::error!(
            "redirect url not found in headers, code: {}",
            redirect_rsp.status()
        );
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };

    (
        StatusCode::OK,
        Json(TopupAccountMobileResponse {
            order_id: &order_id,
            topup_amount: topup.as_str(),
            amount_cny_fen: pay_amount.amount_cny_fen,
            service_fee_rate: pay_amount.service_fee_rate,
            jump_url: redirected_url.to_str().unwrap_or_default(),
        }),
    )
        .into_response()
}
