//! Contact various upstream services.
use std::{sync::LazyLock, time::Duration};

use async_openai::types::CompletionUsage;
use axum::{body::Body, http::HeaderValue};
use http_body_util::BodyExt as _;
use hyper::{
    body::Buf as _,
    header::{AUTHORIZATION, CONTENT_TYPE},
    Method, Request, StatusCode, Uri, Version,
};
use mime::APPLICATION_JSON;
use serde::Serialize;
use tokio::time::sleep;

use crate::{
    handler::{CheckQuota, FreezeId},
    parser::DataUsage,
    AppState,
};

static CHECK_API_KEY_URI: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal/user/check_api_key"));
// TODO:
// static DEDUCT_DATA_USAGE_URI: LazyLock<Uri> =
//     LazyLock::new(|| Uri::from_static("http://internal/user/deduct_data_usage"));
static CHECK_AND_FREEZE_QUOTA_URI: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal/user/check_and_freeze_quota"));
static DEDUCT_AND_UNFREEZE_URI: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal/user/deduct_and_unfreeze_quota"));
const MAX_COMPLETION_USAGE: u32 = 4096;

impl AppState {
    /// This should return:
    /// 1. current balance
    /// 2. various limits
    pub async fn check_api_key(&self, bearer: &str) -> bool {
        let req = match Request::builder()
            .version(Version::HTTP_2)
            .method(Method::GET)
            .uri(&*CHECK_API_KEY_URI)
            .header(AUTHORIZATION, format!("bearer {}", bearer))
            .body(Body::empty())
        {
            Ok(req) => req,
            Err(e) => {
                log::warn!("error building request to check_api_key: {}", e);
                return false;
            }
        };
        let rsp = match self.h2c_client.request(req).await {
            Ok(rsp) => rsp,
            Err(e) => {
                log::error!("error makeing request to check_api_key: {}", e);
                return false;
            }
        };
        rsp.status().is_success()
    }

    /// check credit and freeze credit
    pub async fn check_and_freeze_quota(
        &self,
        model_id: &str,
        bearer: &str,
        input_token_estimate: i32,
    ) -> CheckQuota {
        #[derive(Serialize)]
        struct CreditCheck<'a> {
            model_id: &'a str,
            input_token_estimate: i32,
        }

        let Ok(json_value) = serde_json::to_string(&CreditCheck {
            model_id,
            input_token_estimate,
        }) else {
            return CheckQuota::InternalError;
        };

        let req = match Request::builder()
            .version(Version::HTTP_2)
            .method(Method::POST)
            .uri(&*CHECK_AND_FREEZE_QUOTA_URI)
            .header(AUTHORIZATION, format!("bearer {}", bearer))
            .header(
                CONTENT_TYPE,
                HeaderValue::from_static(APPLICATION_JSON.as_ref()),
            )
            .body(json_value.into())
        {
            Ok(req) => req,
            Err(e) => {
                log::warn!("error building request to check_and_freeze_quota: {}", e);
                return CheckQuota::InternalError;
            }
        };
        let Ok(rsp) = self.h2c_client.request(req).await else {
            log::error!("error calling check_and_freeze_quota");
            return CheckQuota::InternalError;
        };
        match rsp.status() {
            StatusCode::OK => {
                let Ok(rsp) = rsp.into_body().collect().await else {
                    return CheckQuota::InternalError;
                };
                let mut rsp = rsp.aggregate();
                if rsp.remaining() != 8 {
                    return CheckQuota::InternalError;
                }
                CheckQuota::Ok(rsp.get_u64())
            }
            StatusCode::UNAUTHORIZED => CheckQuota::InvalidApiKey,
            StatusCode::TOO_MANY_REQUESTS => {
                let Ok(rsp) = rsp.into_body().collect().await else {
                    return CheckQuota::InternalError;
                };
                if rsp.to_bytes().starts_with(b"insufficient_quota") {
                    CheckQuota::InsufficentBalance
                } else {
                    CheckQuota::RateLimit
                }
            }
            _ => CheckQuota::InternalError,
        }
    }

    pub async fn deduct_data_usage(&self, data_usage: DataUsage) {
        // TODO: send this to deduct usage
        log::info!("data usage: {}", data_usage.0)
    }

    // Pass `usage: None` to use maximum token estimation.
    //
    // Returns true on success
    pub async fn unfreeze_and_deduct(
        &self,
        model_id: String,
        freeze_id: FreezeId,
        usage: Option<CompletionUsage>,
        prompt_token_estimate: i32,
    ) -> bool {
        /// When on rare occasions, we failed to obtain usage from openai,
        /// we use estimated token usage.
        fn max_usage_estimation(prompt_tokens: u32) -> CompletionUsage {
            CompletionUsage {
                prompt_tokens,
                completion_tokens: MAX_COMPLETION_USAGE,
                total_tokens: prompt_tokens + MAX_COMPLETION_USAGE,
            }
        }
        let usage = usage.unwrap_or_else(|| max_usage_estimation(prompt_token_estimate as u32));
        log::info!("usage for freeze id {}: {:?}", freeze_id, usage);

        let deduct_quota = DeductQuota {
            model_id: &model_id,
            freeze_id,
            usage: &usage,
        };

        const MAX_RETRY: u8 = 60;
        const RETRY_GAP: u64 = 5;
        let mut retry = 0;
        loop {
            if let Some(success) = self.send_unfreeze_and_deduct(&deduct_quota).await {
                break success;
            }
            if retry < MAX_RETRY {
                retry += 1;
                log::error!(
                    "will retry freeze_id={freeze_id} in {RETRY_GAP} sec ({retry}/{MAX_RETRY})"
                );
                sleep(Duration::from_secs(RETRY_GAP)).await;
            } else {
                log::error!("!! failed to deduct freeze_id={freeze_id}");
            }
        }
    }

    // return `Some(success)` to break loop, `None` to keep trying
    async fn send_unfreeze_and_deduct(&self, deduct_quota: &DeductQuota<'_>) -> Option<bool> {
        let Ok(json_value) = serde_json::to_string(deduct_quota) else {
            log::error!("`DeductQuota` json serialization error");
            return Some(false);
        };
        let req = match Request::builder()
            .version(Version::HTTP_2)
            .method(Method::POST)
            .uri(&*DEDUCT_AND_UNFREEZE_URI)
            .header(
                CONTENT_TYPE,
                HeaderValue::from_static(APPLICATION_JSON.as_ref()),
            )
            .body(json_value.into())
        {
            Ok(req) => req,
            Err(e) => {
                log::error!("error building request to deduct_and_unfreeze_quota: {}", e);
                return Some(false);
            }
        };
        if let Ok(rsp) = self.h2c_client.request(req).await {
            if rsp.status().is_success() {
                return Some(true);
            }
        }
        log::error!("error calling check_and_freeze_quota");
        None
    }
}

#[derive(Serialize)]
struct DeductQuota<'a> {
    model_id: &'a str,
    freeze_id: FreezeId,
    usage: &'a CompletionUsage,
}
