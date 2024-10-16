use axum::{body::Bytes, extract::State, response::Response};
use endpoints::DB_GET_ACCOUNT;
use h2c_client::utils::AxumHttpClient as _;
use h5zhifu::UnsignedRequest;
use hyper::Method;
use rust_decimal::Decimal;

use crate::{auth_middleware::UserId, AppState, CONF};

pub async fn get_account_info(State(app): State<AppState>, UserId(user_id): UserId) -> Response {
    app.db_client
        .request_bytes(
            Method::GET,
            &DB_GET_ACCOUNT,
            Bytes::copy_from_slice(&user_id.to_be_bytes()),
        )
        .await
}

pub async fn top_up_account(
    State(app): State<AppState>,
    UserId(user_id): UserId,
    usd_amount: Decimal,
) -> Response {
    // TODO: check Decimal scale factor <= 2
    // TODO: currency conversion
    // TODO: create pending payment
    const PAY_TYPE: &str = "wechat";
    h5zhifu::create_order(
        &app.http_client,
        UnsignedRequest {
            amount,
            app_id: CONF.h5_zhifu.app_id,
            description: "todo",
            notify_url: endpoints::H5_ZHIFU_NOTIFICATION,
            out_trade_no: todo!(),
            pay_type: PAY_TYPE,
        },
        &CONF.h5_zhifu.app_secret,
    )
    .await;
    Ok(())
}
