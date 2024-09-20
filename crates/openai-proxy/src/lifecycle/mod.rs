//! This module manages openai request life cycle
//! Contact various upstream services.

use auth::api_key::ApiKeyInfo;
use openai_apikey_manager::OpenAiCredential;
use policy::pricing::ModelPricing;
use s0_init_tx::PendingTransactionResponse;

use crate::{
    openai::{headers::RateLimitInfoWithImage, types::CompletionUsage},
    parser::DataUsage,
    tokenizer::TokenCount,
};
pub mod rate_limiter;
mod s0_init_tx;
mod s1_check_tx;
mod s2_finalize_tx;

pub use s2_finalize_tx::Finalizable;

#[must_use]
pub struct TxInit {
    pub tx_info: PendingTransactionResponse,
    pub api_key_info: ApiKeyInfo,
    pub cred: OpenAiCredential,
}

#[must_use]
pub struct TxInfoWithDataUsage {
    pub tx_info: PendingTransactionResponse,
    pub api_key_info: ApiKeyInfo,
    pub data_usage: DataUsage,
}

impl TxInfoWithDataUsage {
    pub fn with_estimate(
        self,
        model: String,
        pricing: ModelPricing,
        token_count: TokenCount,
    ) -> TxInfoWithTokenEstimate {
        TxInfoWithTokenEstimate {
            tx_info: self.tx_info,
            api_key_info: self.api_key_info,
            data_usage: self.data_usage,
            model,
            pricing,
            token_count,
        }
    }
}

#[must_use]
pub struct TxInfoWithTokenEstimate {
    pub tx_info: PendingTransactionResponse,
    pub api_key_info: ApiKeyInfo,
    pub data_usage: DataUsage,
    pub model: String,
    pub pricing: ModelPricing,
    pub token_count: TokenCount,
}

impl TxInfoWithTokenEstimate {
    pub fn only_data_usage(self) -> TxInfoWithDataUsage {
        TxInfoWithDataUsage {
            tx_info: self.tx_info,
            api_key_info: self.api_key_info,
            data_usage: self.data_usage,
        }
    }
}

#[must_use]
pub struct TxInfoWithRateLimit {
    pub tx_info: PendingTransactionResponse,
    pub api_key_info: ApiKeyInfo,
    pub data_usage: DataUsage,
    pub model: String,
    pub pricing: ModelPricing,
    pub token_count: TokenCount,
    pub rate_limit_info: RateLimitInfoWithImage,
}

impl TxInfoWithRateLimit {
    pub fn only_data_usage(self) -> TxInfoWithDataUsage {
        TxInfoWithDataUsage {
            tx_info: self.tx_info,
            api_key_info: self.api_key_info,
            data_usage: self.data_usage,
        }
    }

    pub fn with_completion_usage(
        self,
        completion_usage: CompletionUsage,
    ) -> TxInfoWithCompletionUsage {
        TxInfoWithCompletionUsage {
            txid: self.tx_info.transaction_id,
            api_key_info: self.api_key_info,
            data_usage: self.data_usage,
            model: self.model,
            pricing: self.pricing,
            rate_limit_info: self.rate_limit_info,
            completion_usage,
        }
    }
}

#[must_use]
pub struct TxInfoWithCompletionUsage {
    pub txid: u64,
    pub api_key_info: ApiKeyInfo,
    pub data_usage: DataUsage,
    pub model: String,
    pub pricing: ModelPricing,
    pub rate_limit_info: RateLimitInfoWithImage,
    pub completion_usage: CompletionUsage,
}
