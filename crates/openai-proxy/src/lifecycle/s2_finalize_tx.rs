//! complete the transaction.
//! - compute spend amount
//! - complete the pending transaction
use std::time::Duration;

use auth::api_key::ApiKeyInfo;
use rust_decimal::Decimal;

use crate::{upstream::Finalize, AppState};

use super::{
    concurrency::ConcurrencyLimiter, TxInfoWithCompletionUsage, TxInfoWithDataUsage,
    TxInfoWithRateLimit,
};

impl Finalizable for TxInfoWithDataUsage {
    fn txid(&self) -> u64 {
        self.tx_info.transaction_id
    }
    fn api_key_info(&self) -> &ApiKeyInfo {
        &self.api_key_info
    }
    fn model(&self) -> &str {
        ""
    }
    fn prompt_tokens(&self) -> u32 {
        0
    }
    fn completion_tokens(&self) -> u32 {
        0
    }
    fn data_usage(&self) -> u32 {
        self.data_usage.0 as u32
    }
    fn token_cost(&self) -> Decimal {
        Decimal::ZERO
    }
    fn data_pricing_per_byte(&self) -> &Decimal {
        &self.data_pricing
    }
    fn input_cost_per_token(&self) -> &Decimal {
        &Decimal::ZERO
    }
    fn output_cost_per_token(&self) -> &Decimal {
        &Decimal::ZERO
    }
}

impl Finalizable for TxInfoWithRateLimit {
    fn txid(&self) -> u64 {
        self.tx_info.transaction_id
    }
    fn api_key_info(&self) -> &ApiKeyInfo {
        &self.api_key_info
    }
    fn model(&self) -> &str {
        &self.model
    }
    fn prompt_tokens(&self) -> u32 {
        self.token_count.token_count
    }
    fn completion_tokens(&self) -> u32 {
        self.pricing.max_output_token
    }
    fn data_usage(&self) -> u32 {
        self.data_usage.0 as u32
    }
    fn data_pricing_per_byte(&self) -> &Decimal {
        &self.data_pricing
    }
    fn input_cost_per_token(&self) -> &Decimal {
        &self.pricing.input_cost_per_token
    }
    fn output_cost_per_token(&self) -> &Decimal {
        &self.pricing.output_cost_per_token
    }
}

impl Finalizable for TxInfoWithCompletionUsage {
    fn txid(&self) -> u64 {
        self.txid
    }
    fn api_key_info(&self) -> &ApiKeyInfo {
        &self.api_key_info
    }
    fn model(&self) -> &str {
        &self.model
    }
    fn prompt_tokens(&self) -> u32 {
        self.completion_usage.prompt_tokens
    }
    fn completion_tokens(&self) -> u32 {
        self.completion_usage.completion_tokens
    }
    fn data_usage(&self) -> u32 {
        self.data_usage.0 as u32
    }
    fn data_pricing_per_byte(&self) -> &Decimal {
        &self.data_pricing
    }
    fn input_cost_per_token(&self) -> &Decimal {
        &self.pricing.input_cost_per_token
    }
    fn output_cost_per_token(&self) -> &Decimal {
        &self.pricing.output_cost_per_token
    }
}

// finalize transaction

const MAX_RETRY: u64 = 10;

#[inline]
fn exponential_backoff(retry: u64) -> Duration {
    Duration::from_secs(1 << retry)
}

// deregister concurrency counter
async fn deregister_concurrency(app: &AppState, finalize: &Finalize<'_>) {
    let api_key_info = finalize.api_key_info;
    let limiter = ConcurrencyLimiter(&app.key_store);
    let end_result = if api_key_info.is_sub_key {
        // sub key
        limiter.end(&api_key_info.key).await
    } else {
        // main key
        limiter.end(&api_key_info.user_id.to_be_bytes()).await
    };
    if let Err(e) = end_result {
        log::error!("failed to deregister concurrency: {}", e);
    }
}

// finalize transaction
pub trait Finalizable: Sized + Send + 'static {
    fn finalize(self, app: &AppState) {
        let app = app.clone();
        tokio::spawn(async move {
            let finalize = &self.as_finalize();
            deregister_concurrency(&app, finalize).await;
            for retry in 0..MAX_RETRY {
                let res = app.finalize_tx(finalize).await;
                if res.status().is_success() {
                    return;
                }
                tokio::time::sleep(exponential_backoff(retry)).await;
                log::warn!("retrying finalize tx: {}", retry);
            }
            log::error!("finalize tx failed after {} retries", MAX_RETRY);
        });
    }
    fn as_finalize(&self) -> Finalize<'_> {
        Finalize {
            txid: self.txid(),
            api_key_info: self.api_key_info(),
            model: self.model(),
            prompt_tokens: self.prompt_tokens(),
            completion_tokens: self.completion_tokens(),
            data_usage: self.data_usage(),
            token_cost: self.token_cost(),
            data_cost: self.data_cost(),
        }
    }
    fn txid(&self) -> u64;
    fn api_key_info(&self) -> &ApiKeyInfo;
    fn model(&self) -> &str;
    fn prompt_tokens(&self) -> u32;
    fn completion_tokens(&self) -> u32;
    fn data_usage(&self) -> u32;
    fn data_pricing_per_byte(&self) -> &Decimal;
    fn input_cost_per_token(&self) -> &Decimal;
    fn output_cost_per_token(&self) -> &Decimal;
    fn token_cost(&self) -> Decimal {
        self.input_cost_per_token() * Decimal::new(self.prompt_tokens() as i64, 0)
            + self.output_cost_per_token() * Decimal::new(self.completion_tokens() as i64, 0)
    }
    fn data_cost(&self) -> Decimal {
        self.data_pricing_per_byte() * Decimal::new(self.data_usage() as i64, 0)
    }
}
