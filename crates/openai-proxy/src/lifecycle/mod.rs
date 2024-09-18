//! This module manages openai request life cycle
//! Contact various upstream services.
mod init_tx;
pub mod rate_limiter;

use std::time::Duration;

use crate::openai::types::CompletionUsage;
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use endpoints::*;
use h2c_client::utils::AxumHttpClient as _;
use http_body_util::BodyExt as _;
use hyper::{Method, StatusCode};
use serde::{Deserialize, Serialize};

use crate::{parser::DataUsage, AppState};

#[derive(Deserialize)]
pub struct OpenAiCredential {
    pub api_key: String,
    pub org_id: Option<String>,
    pub project_id: Option<String>,
}

#[derive(Deserialize)]
pub struct InitApiTxResponse {
    pub txid: u64,
    pub cred: OpenAiCredential,
}

#[derive(Serialize)]
struct OnDataUsage {
    txid: u64,
    data_usage: usize,
}

#[derive(Serialize)]
struct OnInputTokenEstimate {
    txid: u64,
    input_token_estimate: u32,
}

#[derive(Serialize)]
struct OnCompletionUsage<'a> {
    txid: u64,
    completion_usage: Option<&'a CompletionUsage>,
}

// up to 10 retries, exponential backoff.
const MAX_RETRY: usize = 10;

#[inline]
fn exponential_retry(n: usize) -> Duration {
    Duration::from_secs(1 << n)
}

impl AppState {
    /// We don't retry this, as this usually is very small amount.
    /// And failure should occur only when the service is down,
    /// which is also rare.
    pub async fn on_data_usage(&self, txid: u64, data_usage: DataUsage) -> Result<(), Response> {
        let rsp = self
            .manager_client
            .request_json(
                Method::POST,
                &PROXY_ON_DATA_USAGE,
                &OnDataUsage {
                    txid,
                    data_usage: data_usage.0,
                },
            )
            .await;

        if rsp.status().is_success() {
            Ok(())
        } else {
            Err(rsp)
        }
    }

    pub async fn on_input_token_estimate(
        &self,
        txid: u64,
        input_token_estimate: u32,
    ) -> Result<(), Response> {
        let rsp = self
            .manager_client
            .request_json(
                Method::POST,
                &PROXY_ON_INPUT_TOKEN_ESTIMATE,
                &OnInputTokenEstimate {
                    txid,
                    input_token_estimate,
                },
            )
            .await;

        if rsp.status().is_success() {
            Ok(())
        } else {
            Err(rsp)
        }
    }

    /// Only this comes with a retry mechanism
    pub async fn on_completion_usage(&self, txid: u64, completion_usage: Option<CompletionUsage>) {
        let app = self.clone();
        tokio::spawn(async move {
            for n in 0..MAX_RETRY {
                let result = app
                    .try_on_completion_usage(txid, completion_usage.as_ref())
                    .await;
                match result {
                    Ok(_) => break,
                    Err(e) => {
                        log::warn!(
                            "Failed to send completion usage (code: {}), retrying in {} sec",
                            e.status(),
                            exponential_retry(n).as_secs()
                        );
                    }
                }
                tokio::time::sleep(exponential_retry(n)).await;
            }
            log::error!(
                "Failed to send completion usage after {} retries",
                MAX_RETRY
            );
        });
    }

    async fn try_on_completion_usage(
        &self,
        txid: u64,
        completion_usage: Option<&CompletionUsage>,
    ) -> Result<(), Response> {
        let rsp = self
            .manager_client
            .request_json(
                Method::POST,
                &PROXY_ON_COMPLETION_USAGE,
                &OnCompletionUsage {
                    txid,
                    completion_usage,
                },
            )
            .await;

        if rsp.status().is_success() {
            Ok(())
        } else {
            Err(rsp)
        }
    }
}
