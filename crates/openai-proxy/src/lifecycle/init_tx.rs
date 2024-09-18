use std::sync::LazyLock;

use crate::{AppState, CONF};
use auth::api_key::{ApiKeyInfo, HMACKey};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use endpoints::*;
use futures::FutureExt;
use h2c_client::utils::AxumHttpClient as _;
use http_body_util::BodyExt;
use hyper::{Method, StatusCode};
use rust_decimal::Decimal;
use serde::Deserialize;

static API_KEY_SECRET: LazyLock<HMACKey> = LazyLock::new(|| {
    let api_key_secret = std::fs::read_to_string(&CONF.api_key_secret).unwrap();
    HMACKey::from_base64(api_key_secret.replace('\n', "").trim()).unwrap()
});

pub struct TxLifeCycle {
    txid: u64,
    api_key_info: ApiKeyInfo,
}

impl AppState {
    pub async fn init_tx(&self, bearer: &str) -> Result<TxLifeCycle, Response> {
        let api_key_info = step_0_verify_api_key(bearer)?;
        let tx_info = step_1_create_pending_tx(&self, &api_key_info).await?;
        // next step: get rate limit policy, how to do?
        Ok(())
    }
}

#[inline]
fn step_0_verify_api_key(bearer: &str) -> Result<ApiKeyInfo, Response> {
    API_KEY_SECRET
        .verify_without_check_user(bearer)
        .map_err(|_| StatusCode::FORBIDDEN.into_response())
}

/// This would return NOT_FOUND if the apikey does not exist.
/// And would lock apikey on success.
/// TODO: test this.
async fn step_1_create_pending_tx(
    app: &AppState,
    api_key_info: &ApiKeyInfo,
) -> Result<PendingTransactionResponse, Response> {
    let rsp = app
        .db
        .request_bytes(
            Method::POST,
            &DB_CREATE_PENDING_TRANSACTION,
            Bytes::copy_from_slice(&api_key_info.key),
        )
        .await;
    if rsp.status().is_success() {
        let Ok(bytes) = rsp.into_body().collect().await.map(|c| c.to_bytes()) else {
            return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
        };
        serde_json::from_slice(bytes.as_ref()).map_err(|e| {
            log::error!(
                "Failed to parse response from db {}: {}",
                &*DB_CREATE_PENDING_TRANSACTION,
                e
            );
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        })
    } else {
        Err(rsp)
    }
}

#[derive(Deserialize)]
pub struct PendingTransactionResponse {
    transaction_id: u64,
    accumulated_topup: Decimal,
    sub_api_key_accumulated_topup: Option<Decimal>,
}
