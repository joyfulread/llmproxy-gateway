//! complete the transaction.
//! - compute spend amount
//! - complete the pending transaction
use std::time::Duration;

use auth::api_key::ApiKeyInfo;
use rust_decimal::Decimal;

use crate::{
    upstream::{CreditType, Finalize},
    AppState,
};

use super::{TxInfoWithCompletionUsage, TxInfoWithDataUsage, TxInfoWithRateLimit};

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
        for retry in 0..MAX_RETRY {
            let res = app.finalize_tx(&finalize).await;
            if res.status().is_success() {
                return;
            }
            tokio::time::sleep(exponential_backoff(retry)).await;
            log::warn!("retrying finalize tx: {}", retry);
        }
        log::error!("finalize tx failed after {} retries", MAX_RETRY);
    });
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
