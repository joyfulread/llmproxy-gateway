//! check the transaction
//! - rate limit
//! - credit freeze

use axum::response::{IntoResponse, Response};
use endpoints::DB_FREEZE_CREDIT;
use h2c_client::utils::AxumHttpClient as _;
use hyper::{Method, StatusCode};
use policy::rate_limit::RateLimitPolicy;
use rust_decimal::Decimal;
use serde::Serialize;

use crate::{error_responses::RATE_LIMIT_ERR, openai::headers::RateLimitInfoWithImage, AppState};

use super::{
    rate_limiter::{Exceeded, MinuteDayRateLimit, MinuteDayRateLimiter},
    s2_finalize_tx::CreditType,
    TxInfoWithRateLimit, TxInfoWithTokenEstimate,
};

impl AppState {
    pub async fn check_tx(
        &self,
        info: TxInfoWithTokenEstimate,
    ) -> Result<TxInfoWithRateLimit, (TxInfoWithTokenEstimate, Response)> {
        let policy = match step0_get_rate_limit_policy(&self, &info) {
            Ok(policy) => policy,
            Err(rsp) => return Err((info, rsp)),
        };
        let rate_limit = match step1_execute_rate_limit(&self, policy, &info).await {
            Ok(rate_limit) => rate_limit,
            Err(rsp) => return Err((info, rsp)),
        };
        let rate_limit_info = RateLimitInfoWithImage::from_limit_and_remain(policy, &rate_limit);

        // returns error response if rate limit exceeded
        if !matches!(rate_limit.exceeded, Exceeded::Not) {
            let mut response =
                (StatusCode::TOO_MANY_REQUESTS, RATE_LIMIT_ERR.to_string()).into_response();
            rate_limit_info.insert_header_map(response.headers_mut());
            return Err((info, response));
        }

        match step2_credit_freeze(&self, &info).await {
            Ok(_) => (),
            Err(rsp) => return Err((info, rsp)),
        }
        Ok(TxInfoWithRateLimit {
            tx_info: info.tx_info,
            api_key_info: info.api_key_info,
            data_usage: info.data_usage,
            model: info.model,
            pricing: info.pricing,
            token_count: info.token_count,
            rate_limit_info,
        })
    }
}

fn step0_get_rate_limit_policy<'a>(
    app: &'a AppState,
    info: &TxInfoWithTokenEstimate,
) -> Result<&'a RateLimitPolicy, Response> {
    let accumulated_topup = &info
        .tx_info
        .sub_api_key_accumulated_topup
        .unwrap_or(info.tx_info.accumulated_topup);
    match app
        .rate_limit_policy
        .get_policy(&info.model, accumulated_topup)
    {
        Some(policy) => Ok(policy),
        None => {
            log::error!("Rate limit policy not found for model {}", info.model);
            Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
    }
}

async fn step1_execute_rate_limit<'a>(
    app: &'a AppState,
    policy: &RateLimitPolicy,
    info: &TxInfoWithTokenEstimate,
) -> Result<MinuteDayRateLimit, Response> {
    let limiter = MinuteDayRateLimiter(&app.key_store);
    let limiter_result = if info.api_key_info.is_sub_key {
        // use api key as limit key for sub key
        let limit_key = &info.api_key_info.key;
        limiter
            .observe(
                limit_key,
                policy,
                info.token_count.token_count,
                info.token_count.image_count,
            )
            .await
    } else {
        // use user id as limit key for main key
        let limit_key = &info.api_key_info.user_id.to_be_bytes();
        limiter
            .observe(
                limit_key,
                policy,
                info.token_count.token_count,
                info.token_count.image_count,
            )
            .await
    };
    match limiter_result {
        Ok(limit) => Ok(limit),
        Err(e) => Err((StatusCode::INTERNAL_SERVER_ERROR, e).into_response()),
    }
}

#[derive(Serialize)]
pub struct FreezeCredit {
    txid: u64,
    credit_type: CreditType,
    amount: Decimal,
}

async fn step2_credit_freeze(
    app: &AppState,
    info: &TxInfoWithTokenEstimate,
) -> Result<(), Response> {
    let amount = Decimal::new(info.token_count.token_count as i64, 0)
        * info.pricing.input_cost_per_token
        + Decimal::new(info.pricing.max_output_token as i64, 0)
            * info.pricing.output_cost_per_token;
    let credit_type = if info.api_key_info.is_sub_key {
        CreditType::SubApiKey(info.api_key_info.key)
    } else {
        CreditType::Main(info.api_key_info.user_id)
    };
    let rsp = app
        .db
        .request_json(
            Method::POST,
            &DB_FREEZE_CREDIT,
            &FreezeCredit {
                txid: info.tx_info.transaction_id,
                credit_type,
                amount,
            },
        )
        .await;
    if rsp.status().is_success() {
        Ok(())
    } else {
        Err(rsp)
    }
}
