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
use openai::{chat::CreateChatCompletionRequest, error::ApiError, types::CompletionUsage};
use tokio::sync::oneshot;

use crate::{openai_chat::chat_complete, AppState};

pub type UserID = u64;
const INSUFFICIENT_BALANCE_MSG: &str =
    "You exceeded your current quota, please check your plan and billing details.";
static INSUFFICIENT_BALANCE_ERR: LazyLock<String> = LazyLock::new(|| {
    serde_json::to_string(&ApiError {
        message: INSUFFICIENT_BALANCE_MSG.to_string(),
        r#type: Some("insufficient_quota".to_string()),
        param: None,
        code: Some("insufficient_quota".to_string()),
    })
    .unwrap()
});

#[allow(dead_code)]
pub enum CheckCredit {
    Ok(UserID),
    InvalidToken,
    InsufficentBalance,
}

async fn fast_check_permission(_bearer: &str) -> bool {
    false
}

async fn check_credit(_model: &str, _bearer: &str, _token_estimate: usize) -> CheckCredit {
    CheckCredit::InvalidToken
}

fn deduct_credit(
    _user_id: UserID,
    _model: &str,
    _usage: oneshot::Receiver<Result<CompletionUsage, ()>>,
) {
}

pub async fn handle_chat_completion(
    State(app): State<AppState>,
    TypedHeader(auth): TypedHeader<Authorization<Bearer>>,
    Json(request): Json<CreateChatCompletionRequest>,
) -> Response {
    let bearer = auth.token();
    if !fast_check_permission(bearer).await {
        return StatusCode::UNAUTHORIZED.into_response();
    }

    let model = request.model.clone();
    let user_id = match check_credit(&model, bearer, 0).await {
        CheckCredit::Ok(user_id) => user_id,
        CheckCredit::InvalidToken => {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        CheckCredit::InsufficentBalance => {
            // API returns 429 also when insufficient balance.
            let rsp = (
                StatusCode::TOO_MANY_REQUESTS,
                INSUFFICIENT_BALANCE_ERR.as_str(),
            );
            return rsp.into_response();
        }
    };
    let (result, usage) = chat_complete(&app.client, request).await;
    deduct_credit(user_id, &model, usage);
    result.into_response()
}
