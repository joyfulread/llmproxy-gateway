use std::{sync::LazyLock, time::Duration};

use axum::{body::Body, http::HeaderValue};
use http_body_util::BodyExt as _;
use hyper::{
    body::Buf as _,
    header::{AUTHORIZATION, CONTENT_TYPE},
    Method, Request, StatusCode, Uri, Version,
};
use mime::APPLICATION_JSON;
use openai::types::CompletionUsage;
use serde::Serialize;
use tokio::{sync::oneshot, time::sleep};

use crate::{
    handler::{CheckQuota, FreezeId},
    AppState,
};

static CHECK_API_KEY_URI: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal/user/check_api_key"));
static CHECK_AND_FREEZE_QUOTA_URI: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal/user/check_and_freeze_quota"));
static DEDUCT_AND_UNFREEZE_URI: LazyLock<Uri> =
    // TODO: this has to be atomic, return 200 even if balance not enough
    LazyLock::new(|| Uri::from_static("http://internal/user/deduct_and_unfreeze_quota"));
const MAX_COMPLETION_USAGE: u32 = 4096;

impl AppState {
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
        data_usage: usize,
    ) -> CheckQuota {
        #[derive(Serialize)]
        struct CreditCheck<'a> {
            model_id: &'a str,
            input_token_estimate: i32,
            data_usage: usize,
        }

        let Ok(json_value) = serde_json::to_string(&CreditCheck {
            model_id,
            input_token_estimate,
            data_usage,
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

    // returns true on success
    pub async fn unfreeze_and_deduct(
        &self,
        model_id: String,
        freeze_id: FreezeId,
        data_usage: usize,
        usage: oneshot::Receiver<Result<CompletionUsage, ()>>,
        prompt_token_estimate: i32,
    ) {
        #[derive(Serialize)]
        struct DeductQuota<'a> {
            model_id: &'a str,
            freeze_id: FreezeId,
            data_usage: usize,
            usage: &'a CompletionUsage,
        }
        /// When on rare occasions, we failed to obtain usage from openai,
        /// we use estimated token usage.
        fn max_usage_estimation(prompt_tokens: u32) -> CompletionUsage {
            CompletionUsage {
                prompt_tokens,
                completion_tokens: MAX_COMPLETION_USAGE,
                total_tokens: prompt_tokens + MAX_COMPLETION_USAGE,
            }
        }
        let h2_client = self.h2c_client.clone();
        tokio::spawn(async move {
            let usage = match usage.await {
                Ok(Ok(usage)) => usage,
                Ok(Err(_)) => {
                    log::warn!("error from openai or internal error, not deducting");
                    CompletionUsage {
                        prompt_tokens: 0,
                        completion_tokens: 0,
                        total_tokens: 0,
                    }
                }
                Err(_) => {
                    log::warn!("not getting usage, using estimation");
                    max_usage_estimation(prompt_token_estimate as u32)
                }
            };
            log::info!("usage for freeze id {}: {:?}", freeze_id, usage);
            const MAX_RETRY: u8 = 60;
            const RETRY_GAP: u64 = 5;
            let mut retry = 0;
            loop {
                let Ok(json_value) = serde_json::to_string(&DeductQuota {
                    model_id: &model_id,
                    data_usage,
                    freeze_id,
                    usage: &usage,
                }) else {
                    log::error!("`DeductQuota` json serialization error");
                    return false;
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
                        return false;
                    }
                };
                if let Ok(rsp) = h2_client.request(req).await {
                    if rsp.status().is_success() {
                        return true;
                    }
                }
                log::error!("error calling check_and_freeze_quota");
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
        });
    }
}
