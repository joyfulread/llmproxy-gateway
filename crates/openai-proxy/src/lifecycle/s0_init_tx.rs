//! initialize transaction
//! - verify api key
//! - gather transaction info
use std::sync::LazyLock;

use crate::{AppState, CONF, REQUEST_BODY_LIMIT};
use auth::{
    api_key::{ApiKeyInfo, HMACKey},
    RandBytes,
};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use endpoints::*;
use h2c_client::utils::AxumHttpClient as _;
use http_body_util::BodyExt;
use hyper::{Method, StatusCode};
use openai_apikey_manager::OpenAiCredential;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use super::TxInit;

static API_KEY_SECRET: LazyLock<HMACKey> = LazyLock::new(|| {
    let api_key_secret = std::fs::read_to_string(&CONF.api_key_secret).unwrap();
    HMACKey::from_base64(api_key_secret.replace('\n', "").trim()).unwrap()
});

impl AppState {
    pub async fn init_tx(&self, bearer: &str) -> Result<TxInit, Response> {
        let api_key_info = step0_verify_api_key(bearer)?;
        let tx_info = step1_create_pending_tx(self, &api_key_info).await?;
        let cred = step2_get_openai_api_key(self).await?;
        Ok(TxInit {
            tx_info,
            api_key_info,
            cred,
        })
    }
}

#[inline]
fn step0_verify_api_key(bearer: &str) -> Result<ApiKeyInfo, Response> {
    API_KEY_SECRET
        .verify_without_check_user(bearer)
        .map_err(|_| StatusCode::FORBIDDEN.into_response())
}

#[derive(Deserialize)]
pub struct PendingTransactionResponse {
    pub transaction_id: u64,
    pub accumulated_topup: Decimal,
    pub sub_api_key_accumulated_topup: Option<Decimal>,
}

#[derive(Serialize)]
pub struct CreatePendingTransactionRequest {
    api_key_id: RandBytes,
    is_sub_key: bool,
    user_id: u32,
    minimum_credit: Decimal,
}

/// This would return NOT_FOUND if the apikey does not exist.
/// And would lock apikey on success.
/// TODO: test this.
async fn step1_create_pending_tx(
    app: &AppState,
    api_key_info: &ApiKeyInfo,
) -> Result<PendingTransactionResponse, Response> {
    let minimum_credit =
        app.pricing_policy.data_pricing_per_byte() * Decimal::new(REQUEST_BODY_LIMIT as i64, 0);
    let rsp = app
        .db
        .request_json(
            Method::POST,
            &DB_CREATE_PENDING_TRANSACTION,
            &CreatePendingTransactionRequest {
                api_key_id: api_key_info.key,
                is_sub_key: api_key_info.is_sub_key,
                user_id: api_key_info.user_id,
                minimum_credit,
            },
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

async fn step2_get_openai_api_key(app: &AppState) -> Result<OpenAiCredential, Response> {
    let rsp = app
        .manager
        .request_bytes(Method::GET, &KEY_MANAGER_GET_API_KEY, Bytes::new())
        .await;
    if rsp.status().is_success() {
        let Ok(bytes) = rsp.into_body().collect().await.map(|c| c.to_bytes()) else {
            return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
        };
        serde_json::from_slice(bytes.as_ref()).map_err(|e| {
            log::error!("Failed to parse OpenAiCredential from key manager: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        })
    } else {
        Err(rsp)
    }
}
