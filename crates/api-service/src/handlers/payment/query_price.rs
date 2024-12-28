use axum::{
    body::Bytes,
    extract::State,
    response::{IntoResponse, Response},
    Json,
};
use endpoints::DB_GET_ACCUMULATED_TOPUP;
use h2c_client::utils::AxumHttpClient as _;
use http_body_util::BodyExt;
use hyper::{Method, StatusCode};
use rust_decimal::prelude::*;
use serde::Serialize;

use crate::{auth_middleware::UserId, AppState};

use super::TopupRequest;

pub async fn query_price(
    State(app): State<AppState>,
    UserId(user_id): UserId,
    Json(topup): Json<TopupRequest>,
) -> Response {
    let pay_amount = match query_pay_amount(&app, user_id, &topup).await {
        Ok(pay_amount) => pay_amount,
        Err(rsp) => return rsp,
    };
    (StatusCode::OK, Json(pay_amount)).into_response()
}

#[derive(Serialize)]
pub(crate) struct PayAmount {
    pub(crate) amount_cny_fen: u64,
    pub(crate) service_fee_rate: Decimal,
}

pub(crate) async fn query_pay_amount(
    app: &AppState,
    user_id: u32,
    topup: &TopupRequest,
) -> Result<PayAmount, Response> {
    let accu_topup = match get_accumulated_topup(app, user_id).await {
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
