use axum::response::Response;
use endpoints::DB_CREATE_PENDING_PAYMENT;
use h2c_client::utils::AxumHttpClient as _;
use hyper::Method;
use rust_decimal::prelude::*;
use serde::Serialize;
use uuid::Uuid;

use crate::{handlers::TopupRequest, AppState};

use super::query_price::PayAmount;

pub(crate) struct CreateOrderInfo<'a> {
    pub(crate) pay_amount: &'a PayAmount,
    pub(crate) topup: &'a TopupRequest,
    pub(crate) order_id: &'a Uuid,
}

#[derive(Serialize)]
struct CreatePendingPayment<'a> {
    id: &'a uuid::Uuid,
    user_id: u32,
    topup_usd_cent: &'a Decimal,
}

impl AppState {
    pub(crate) async fn create_pending_payment(
        &self,
        user_id: u32,
        topup_usd_cent: &Decimal,
    ) -> Result<Uuid, Response> {
        let order_id = uuid::Uuid::now_v7();
        let rsp = self
            .db_client
            .request_json(
                Method::POST,
                &DB_CREATE_PENDING_PAYMENT,
                &CreatePendingPayment {
                    id: &order_id,
                    user_id,
                    topup_usd_cent,
                },
            )
            .await;
        if !rsp.status().is_success() {
            return Err(rsp);
        }
        Ok(order_id)
    }
}
