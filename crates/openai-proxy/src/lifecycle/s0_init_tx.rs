//! initialize transaction
//! - verify api key
//! - gather transaction info

use crate::{
    upstream::{CreatePendingTransactionRequest, PendingTransactionResponse, Refund},
    AppState, API_KEY_SECRET, REQUEST_BODY_LIMIT,
};
use auth::api_key::ApiKeyInfo;
use axum::response::{IntoResponse, Response};
use hyper::StatusCode;
use openai_apikey_manager::OpenAiCredential;
use rust_decimal::Decimal;

use super::{
    concurrency::{ConcurrencyLimiter, DEFAULT_CONCURRENCY_TTL},
    TxInfo, TxInit,
};

impl AppState {
    pub async fn init_tx(&self, bearer: &str) -> Result<TxInit, Response> {
        let api_key_info = step0_verify_api_key(bearer)?;
        let tx_response = step1_create_pending_tx(self, &api_key_info).await?;
        let txid = tx_response.transaction_id;
        let after_created_pending_tx = async move {
            step2_concurrency_limit(self, &api_key_info, &tx_response).await?;
            let cred = match step3_get_openai_api_key(self).await {
                Ok(cred) => cred,
                Err(rsp) => {
                    log::error!("Failed to get openai api key");
                    step2_revert(self, &api_key_info).await?;
                    return Err(rsp);
                }
            };
            let model_black_white_list = match &tx_response.model_black_white_list {
                None => None,
                Some(bw_list) => match serde_json::from_str(bw_list) {
                    Ok(bw_list) => bw_list,
                    Err(e) => {
                        log::error!("Failed to parse model black white list: {}", e);
                        step2_revert(self, &api_key_info).await?;
                        return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
                    }
                },
            };
            Ok::<_, Response>(TxInit {
                tx_info: TxInfo {
                    transaction_id: tx_response.transaction_id,
                    accumulated_topup: tx_response.accumulated_topup,
                    sub_api_key_accumulated_topup: tx_response.sub_api_key_accumulated_topup,
                },
                api_key_info,
                cred,
                model_black_white_list,
            })
        };
        match after_created_pending_tx.await {
            Ok(tx_init) => Ok(tx_init),
            Err(rsp) => {
                step1_revert(self, txid).await?;
                Err(rsp)
            }
        }
    }
}

#[inline]
fn step0_verify_api_key(bearer: &str) -> Result<ApiKeyInfo, Response> {
    API_KEY_SECRET
        .verify_without_check_user(bearer)
        .map_err(|_| StatusCode::FORBIDDEN.into_response())
}

async fn step1_create_pending_tx(
    app: &AppState,
    api_key_info: &ApiKeyInfo,
) -> Result<PendingTransactionResponse, Response> {
    let minimum_credit =
        app.pricing_policy.data_pricing_per_byte() * Decimal::new(REQUEST_BODY_LIMIT as i64, 0);
    app.create_pending_tx(&CreatePendingTransactionRequest {
        api_key_id: api_key_info.key,
        is_sub_key: api_key_info.is_sub_key,
        user_id: api_key_info.user_id,
        minimum_credit,
    })
    .await
}

async fn step1_revert(app: &AppState, txid: u64) -> Result<(), Response> {
    app.refund_pending_tx(&Refund { txid }).await
}

async fn step2_concurrency_limit(
    app: &AppState,
    api_key_info: &ApiKeyInfo,
    tx_response: &PendingTransactionResponse,
) -> Result<(), Response> {
    let limit = app
        .concurrency_policy
        .get_policy(
            tx_response
                .sub_api_key_accumulated_topup
                .as_ref()
                .unwrap_or(&tx_response.accumulated_topup),
        )
        .map_or_else(
            || {
                log::error!("Concurrency limit not found for sub key");
                Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
            },
            Ok,
        )?;
    let limit_result = if api_key_info.is_sub_key {
        // sub key
        ConcurrencyLimiter(&app.key_store)
            .start(&api_key_info.key, limit.get(), DEFAULT_CONCURRENCY_TTL)
            .await
    } else {
        // main key
        ConcurrencyLimiter(&app.key_store)
            .start(
                &api_key_info.user_id.to_be_bytes(),
                limit.get(),
                DEFAULT_CONCURRENCY_TTL,
            )
            .await
    };
    match limit_result {
        Ok(true) => Ok(()),
        Ok(false) => Err(StatusCode::TOO_MANY_REQUESTS.into_response()),
        Err(_) => {
            log::error!("Error executing concurrency limit");
            Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
    }
}

async fn step2_revert(app: &AppState, api_key_info: &ApiKeyInfo) -> Result<(), Response> {
    let limit_result = if api_key_info.is_sub_key {
        // sub key
        ConcurrencyLimiter(&app.key_store)
            .end(&api_key_info.key)
            .await
    } else {
        // main key
        ConcurrencyLimiter(&app.key_store)
            .end(&api_key_info.user_id.to_be_bytes())
            .await
    };
    match limit_result {
        Ok(_) => Ok(()),
        Err(_) => {
            log::error!("Error executing concurrency limit");
            Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
    }
}

async fn step3_get_openai_api_key(app: &AppState) -> Result<OpenAiCredential, Response> {
    app.get_openai_api_key().await
}
