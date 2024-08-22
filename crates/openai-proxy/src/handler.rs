use std::sync::LazyLock;

use axum::{
    extract::State,
    response::{IntoResponse, Response},
    Json,
};
use axum_extra::{
    headers::{authorization::Bearer, Authorization},
    TypedHeader,
};
use hyper::StatusCode;
use openai::{chat::CreateChatCompletionRequest, error::ApiError};

use crate::{
    openai_chat::{chat_complete, count_prompt},
    AppState,
};

const INSUFFICIENT_BALANCE_MSG: &str =
    "You exceeded your current quota, please check your plan and billing details.";
const INVALID_API_MSG: &str = "Incorrect API key provided";
const RATE_LIMIT_MSG: &str = "Rate limit reached for requests";
static INVALID_MODEL_NAME: LazyLock<String> = LazyLock::new(|| {
    serde_json::to_string(&ApiError {
        message: "The model does not exist or you do not have access to it.".to_string(),
        r#type: Some("invalid_request_error".to_string()),
        param: None,
        code: Some("model_not_found".to_string()),
    })
    .unwrap()
});
static INSUFFICIENT_QUOTA: LazyLock<String> = LazyLock::new(|| {
    serde_json::to_string(&ApiError {
        message: INSUFFICIENT_BALANCE_MSG.to_string(),
        r#type: Some("insufficient_quota".to_string()),
        param: None,
        code: Some("insufficient_quota".to_string()),
    })
    .unwrap()
});
static INVALID_API_KEY_ERR: LazyLock<String> = LazyLock::new(|| {
    serde_json::to_string(&ApiError {
        message: INVALID_API_MSG.to_string(),
        r#type: Some("invalid_request_error".to_string()),
        param: None,
        code: Some("invalid_api_key".to_string()),
    })
    .unwrap()
});
static RATE_LIMIT_ERR: LazyLock<String> = LazyLock::new(|| {
    serde_json::to_string(&ApiError {
        message: RATE_LIMIT_MSG.to_string(),
        r#type: Some("rate_limit_error".to_string()),
        param: None,
        code: Some("rate_limit_exceeded".to_string()),
    })
    .unwrap()
});

pub type ChatID = u64;

pub enum CheckQuota {
    Ok(ChatID),
    InvalidApiKey,
    RateLimit,
    InsufficentBalance,
    InternalError,
}

pub async fn handle_chat_completion(
    State(app): State<AppState>,
    TypedHeader(auth): TypedHeader<Authorization<Bearer>>,
    Json(request): Json<CreateChatCompletionRequest>,
) -> Response {
    let bearer = auth.token();
    if !app.check_api_key(bearer).await {
        return StatusCode::UNAUTHORIZED.into_response();
    }

    let model = request.model.clone();
    let Ok(tokenizer) = tiktoken_rs::get_bpe_from_model(&model) else {
        let rsp = (StatusCode::NOT_FOUND, INVALID_MODEL_NAME.as_str());
        return rsp.into_response();
    };
    let prompt_token_estimate = count_prompt(&model, tokenizer, &request);
    let chat_id = match app
        .check_and_freeze_quota(&model, bearer, prompt_token_estimate)
        .await
    {
        CheckQuota::Ok(chat_id) => chat_id,
        CheckQuota::InvalidApiKey => {
            let rsp = (StatusCode::UNAUTHORIZED, INVALID_API_KEY_ERR.as_str());
            return rsp.into_response();
        }
        CheckQuota::RateLimit => {
            let rsp = (StatusCode::TOO_MANY_REQUESTS, RATE_LIMIT_ERR.as_str());
            return rsp.into_response();
        }
        CheckQuota::InsufficentBalance => {
            let rsp = (StatusCode::TOO_MANY_REQUESTS, INSUFFICIENT_QUOTA.as_str());
            return rsp.into_response();
        }
        CheckQuota::InternalError => {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    log::info!("new chat request ChatId={}", chat_id);
    let (result, usage) = chat_complete(&app.openai_client, request).await;
    app.unfreeze_and_deduct(
        bearer.to_string(),
        model,
        chat_id,
        usage,
        prompt_token_estimate as u32,
    )
    .await;
    result.into_response()
}
