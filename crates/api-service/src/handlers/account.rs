use axum::{
    body::Bytes,
    extract::State,
    response::{IntoResponse, Response},
    Json,
};
use endpoints::{DB_GET_ACCOUNT, DB_GET_ACCUMULATED_TOPUP};
use h2c_client::utils::AxumHttpClient as _;
use h5zhifu::UnsignedRequest;
use http_body_util::BodyExt;
use hyper::{Method, StatusCode};
use rust_decimal::prelude::*;
use serde::Deserialize;

use crate::{auth_middleware::UserId, AppState, CONF, PAYMENT_CONFIG};

pub async fn get_account_info(State(app): State<AppState>, UserId(user_id): UserId) -> Response {
    app.db_client
        .request_bytes(
            Method::GET,
            &DB_GET_ACCOUNT,
            Bytes::copy_from_slice(&user_id.to_be_bytes()),
        )
        .await
}

#[derive(Deserialize)]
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

pub async fn top_up_account(
    State(app): State<AppState>,
    UserId(user_id): UserId,
    Json(topup): Json<TopupRequest>,
) -> Response {
    let accu_topup = match get_accumulated_topup(&app, user_id).await {
        Ok(at) => at,
        Err(rsp) => return rsp,
    };
    let cny_fen = app.exch_rate.usd_cent_to_rmb_fen(topup.as_usd_cent());
    let Some(service_fee_rate) = app.service_fee_policy.get_policy(&accu_topup) else {
        log::error!("failed to get service fee policy");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(amount_cny_fen) = (cny_fen * service_fee_rate).ceil().to_u64() else {
        log::error!("failed to calculate CNY fen amount, overflow");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    const PAY_TYPE: &str = "wechat";
    h5zhifu::create_order(
        &app.http_client,
        UnsignedRequest {
            amount: amount_cny_fen,
            app_id: PAYMENT_CONFIG.h5_zhifu.app_id,
            description: topup.as_str(),
            notify_url: endpoints::H5_ZHIFU_NOTIFICATION,
            out_trade_no: todo!(),
            pay_type: PAY_TYPE,
        },
        &PAYMENT_CONFIG.h5_zhifu.app_secret,
    )
    .await;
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
