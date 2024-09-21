//! initialize transaction
//! - verify api key
//! - gather transaction info

use crate::{
    upstream::{CreatePendingTransactionRequest, PendingTransactionResponse},
    AppState, API_KEY_SECRET, REQUEST_BODY_LIMIT,
};
use auth::api_key::ApiKeyInfo;
use axum::response::{IntoResponse, Response};
use hyper::StatusCode;
use openai_apikey_manager::OpenAiCredential;
use rust_decimal::Decimal;

use super::{TxInfo, TxInit};

impl AppState {
    pub async fn init_tx(&self, bearer: &str) -> Result<TxInit, Response> {
        let api_key_info = step0_verify_api_key(bearer)?;
        let pending_transaction_response = step1_create_pending_tx(self, &api_key_info).await?;
        let cred = step2_get_openai_api_key(self).await?;
        Ok(TxInit {
            tx_info: TxInfo {
                transaction_id: pending_transaction_response.transaction_id,
                accumulated_topup: pending_transaction_response.accumulated_topup,
                sub_api_key_accumulated_topup: pending_transaction_response
                    .sub_api_key_accumulated_topup,
            },
            api_key_info,
            cred,
            model_black_white_list: pending_transaction_response.model_black_white_list,
        })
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

async fn step2_get_openai_api_key(app: &AppState) -> Result<OpenAiCredential, Response> {
    app.get_openai_api_key().await
}
