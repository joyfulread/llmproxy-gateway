use axum::{
    body::Bytes,
    response::{IntoResponse, Response},
};
use endpoints::DB_GET_ACCUMULATED_TOPUP;
use h2c_client::{parse_json_rsp, utils::AxumHttpClient as _};
use hyper::{Method, StatusCode};
use rust_decimal::prelude::*;
use serde::Deserialize;

use crate::{handlers::TopupRequest, AppState};

pub(crate) struct PayAmount {
    pub(crate) amount_cny_fen: u64,
    pub(crate) service_fee_rate: Decimal,
}

#[derive(Deserialize)]
#[serde(transparent)]
struct AccumulatedTopup(Decimal);

impl AppState {
    pub(crate) async fn query_pay_amount(
        &self,
        user_id: u32,
        topup: &TopupRequest,
    ) -> Result<PayAmount, Response> {
        let accu_topup = get_accumulated_topup(self, user_id).await?;
        let cny_fen = self.exch_rate.usd_cent_to_rmb_fen(topup.as_usd_cent());
        let service_fee_rate = self.get_service_fee_rate(&accu_topup)?;
        let amount_cny_fen = Self::compute_payment_amount_cny_fen(cny_fen, service_fee_rate)?;
        Ok(PayAmount {
            amount_cny_fen,
            service_fee_rate,
        })
    }

    fn get_service_fee_rate(&self, accu_topup: &Decimal) -> Result<Decimal, Response> {
        let Some(service_fee_rate) = self.service_fee_policy.get_policy(accu_topup) else {
            log::error!("failed to get service fee policy");
            return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
        };
        Ok(service_fee_rate)
    }

    fn compute_payment_amount_cny_fen(
        cny_fen: Decimal,
        service_fee_rate: Decimal,
    ) -> Result<u64, Response> {
        let Some(amount_cny_fen) = (cny_fen * service_fee_rate).ceil().to_u64() else {
            log::error!("failed to calculate CNY fen amount, overflow");
            return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
        };
        Ok(amount_cny_fen)
    }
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
    let topup = parse_json_rsp::<AccumulatedTopup, _>(rsp.into_body()).await?;
    Ok(topup.0)
}
