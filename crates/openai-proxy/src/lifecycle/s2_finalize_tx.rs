//! complete the transaction.
//! - compute spend amount
//! - complete the pending transaction
use std::time::Duration;

use auth::{api_key::ApiKeyInfo, RandBytes};
use axum::response::Response;
use endpoints::DB_FINALIZE_TRANSACTION;
use h2c_client::utils::AxumHttpClient as _;
use hyper::Method;
use rust_decimal::Decimal;
use serde::Serialize;

use crate::AppState;

use super::{TxInfoWithCompletionUsage, TxInfoWithDataUsage, TxInfoWithRateLimit};

#[derive(Serialize)]
pub enum CreditType {
    Main(u32),
    SubApiKey(RandBytes),
}

#[derive(Serialize)]
pub struct Finalize {
    pub txid: u64,
    pub credit_type: CreditType,
    pub spend_amount: Decimal,
}

impl Finalizable for TxInfoWithDataUsage {
    fn spend_amount(&self, app: &AppState) -> Decimal {
        app.pricing_policy.data_pricing_per_byte() * Decimal::new(self.data_usage.0 as i64, 0)
    }
    fn txid(&self) -> u64 {
        self.tx_info.transaction_id
    }
    fn api_key_info(&self) -> &ApiKeyInfo {
        &self.api_key_info
    }
}

impl Finalizable for TxInfoWithRateLimit {
    fn spend_amount(&self, app: &AppState) -> Decimal {
        app.pricing_policy.data_pricing_per_byte() * Decimal::new(self.data_usage.0 as i64, 0)
            + self.pricing.input_cost_per_token
                * Decimal::new(self.token_count.token_count as i64, 0)
            + self.pricing.output_cost_per_token
                * Decimal::new(self.pricing.max_output_token as i64, 0)
    }
    fn txid(&self) -> u64 {
        self.tx_info.transaction_id
    }
    fn api_key_info(&self) -> &ApiKeyInfo {
        &self.api_key_info
    }
}

impl Finalizable for TxInfoWithCompletionUsage {
    fn spend_amount(&self, app: &AppState) -> Decimal {
        app.pricing_policy.data_pricing_per_byte() * Decimal::new(self.data_usage.0 as i64, 0)
            + self.pricing.input_cost_per_token
                * Decimal::new(self.completion_usage.prompt_tokens as i64, 0)
            + self.pricing.output_cost_per_token
                * Decimal::new(self.completion_usage.completion_tokens as i64, 0)
    }
    fn txid(&self) -> u64 {
        self.txid
    }
    fn api_key_info(&self) -> &ApiKeyInfo {
        &self.api_key_info
    }
}

// finalize transaction

const MAX_RETRY: u64 = 10;

#[inline]
fn exponential_backoff(retry: u64) -> Duration {
    Duration::from_secs(1 << retry)
}

pub fn finalize_tx(app: &AppState, finalize: Finalize) {
    let app = app.clone();
    tokio::spawn(async move {
        let mut retry = 0;
        loop {
            let res = try_finalize_tx(&app, &finalize).await;
            if res.status().is_success() {
                break;
            }
            if retry >= MAX_RETRY {
                log::error!("finalize tx failed after {} retries", retry);
                break;
            }
            retry += 1;
            tokio::time::sleep(exponential_backoff(retry)).await;
            log::warn!("retrying finalize tx: {}", retry);
        }
    });
}

async fn try_finalize_tx(app: &AppState, finalize: &Finalize) -> Response {
    app.db
        .request_json(Method::POST, &DB_FINALIZE_TRANSACTION, finalize)
        .await
}

// finalize transaction
pub trait Finalizable: Sized {
    fn finalize(self, app: &AppState) {
        finalize_tx(app, self.into_finalize(app))
    }
    fn into_finalize(self, app: &AppState) -> Finalize {
        Finalize {
            txid: self.txid(),
            credit_type: if self.api_key_info().is_sub_key {
                CreditType::SubApiKey(self.api_key_info().key)
            } else {
                CreditType::Main(self.api_key_info().user_id)
            },
            spend_amount: self.spend_amount(app),
        }
    }
    fn txid(&self) -> u64;
    fn api_key_info(&self) -> &ApiKeyInfo;
    fn spend_amount(&self, app: &AppState) -> Decimal;
}
