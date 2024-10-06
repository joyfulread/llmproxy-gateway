use std::collections::HashSet;

use crate::{openai::headers::RateLimitInfo, AppState};
use auth::{api_key::ApiKeyInfo, RandBytes};
use axum::response::{IntoResponse as _, Response};
use endpoints::*;
use h2c_client::utils::AxumHttpClient as _;
use http_body_util::BodyExt as _;
use hyper::{Method, StatusCode};
use openai_apikey_manager::{GetApiKeyRequestSerialize, OpenAiCredential};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub struct CreatePendingTransactionRequest {
    pub api_key_id: RandBytes,
    pub is_sub_key: bool,
    pub user_id: u32,
    pub minimum_credit: Decimal,
}

#[derive(Deserialize)]
#[serde(tag = "t", content = "l")]
pub enum ModelBlackWhiteList {
    BlackList(HashSet<String>),
    WhiteList(HashSet<String>),
}

#[derive(Deserialize)]
pub struct PendingTransactionResponse {
    pub transaction_id: u64,
    pub accumulated_topup: Decimal,
    pub sub_api_key_accumulated_topup: Option<Decimal>,
    pub model_black_white_list: Option<String>,
}

#[derive(Serialize)]
pub enum CreditType {
    Main(u32),
    SubApiKey(RandBytes),
}

#[derive(Serialize)]
pub struct FreezeCredit {
    pub txid: u64,
    pub credit_type: CreditType,
    pub amount: Decimal,
}

#[derive(Serialize)]
pub struct Finalize<'a> {
    pub txid: u64,
    pub api_key_info: &'a ApiKeyInfo,
    pub model: &'a str,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub data_usage: u32,
    pub token_cost: Decimal,
    pub data_cost: Decimal,
}

#[derive(Serialize)]
pub struct Refund {
    pub txid: u64,
}

impl AppState {
    pub async fn create_pending_tx(
        &self,
        create: &CreatePendingTransactionRequest,
    ) -> Result<PendingTransactionResponse, Response> {
        let rsp = self
            .db
            .request_json(Method::POST, &DB_CREATE_PENDING_TRANSACTION, create)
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

    pub async fn refund_pending_tx(&self, refund: &Refund) -> Result<(), Response> {
        let rsp = self
            .db
            .request_json(Method::POST, &DB_REFUND_PENDING_TRANSACTION, refund)
            .await;
        if rsp.status().is_success() {
            Ok(())
        } else {
            Err(rsp)
        }
    }

    pub async fn freeze_credit(&self, freeze_credit: &FreezeCredit) -> Result<(), Response> {
        let rsp = self
            .db
            .request_json(Method::POST, &DB_FREEZE_CREDIT, freeze_credit)
            .await;
        if rsp.status().is_success() {
            Ok(())
        } else {
            Err(rsp)
        }
    }

    pub async fn finalize_tx(&self, finalize: &Finalize<'_>) -> Response {
        self.db
            .request_json(Method::POST, &DB_FINALIZE_TRANSACTION, finalize)
            .await
    }
}

// API KEY MANAGER
impl AppState {
    pub async fn manager_update_rate_limit(&self, rate_limit_info: &RateLimitInfo<'_>) -> Response {
        self.manager
            .request_json(
                Method::POST,
                &KEY_MANAGER_UPDATE_RATE_LIMIT,
                rate_limit_info,
            )
            .await
    }

    pub async fn get_openai_api_key(
        &self,
        model: &str,
        api_key_id: &RandBytes,
    ) -> Result<OpenAiCredential, Response> {
        let rsp = self
            .manager
            .request_json(
                Method::GET,
                &KEY_MANAGER_GET_API_KEY,
                &GetApiKeyRequestSerialize { api_key_id, model },
            )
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
}
