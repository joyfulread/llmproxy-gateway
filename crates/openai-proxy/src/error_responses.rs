use std::sync::LazyLock;

use openai::error::ApiError;

pub const INSUFFICIENT_BALANCE_MSG: &str =
    "You exceeded your current quota, please check your plan and billing details.";
pub const INVALID_API_MSG: &str = "Incorrect API key provided";
pub const RATE_LIMIT_MSG: &str = "Rate limit reached for requests";
pub const INVALID_JSON: &str = "We could not parse the JSON body of your request";
pub static INVALID_MODEL_NAME: LazyLock<String> = LazyLock::new(|| {
    serde_json::to_string(&ApiError {
        message: "The model does not exist or you do not have access to it.".to_string(),
        r#type: Some("invalid_request_error".to_string()),
        param: None,
        code: Some("model_not_found".to_string()),
    })
    .unwrap()
});
pub static INSUFFICIENT_QUOTA: LazyLock<String> = LazyLock::new(|| {
    serde_json::to_string(&ApiError {
        message: INSUFFICIENT_BALANCE_MSG.to_string(),
        r#type: Some("insufficient_quota".to_string()),
        param: None,
        code: Some("insufficient_quota".to_string()),
    })
    .unwrap()
});
pub static INVALID_API_KEY_ERR: LazyLock<String> = LazyLock::new(|| {
    serde_json::to_string(&ApiError {
        message: INVALID_API_MSG.to_string(),
        r#type: Some("invalid_request_error".to_string()),
        param: None,
        code: Some("invalid_api_key".to_string()),
    })
    .unwrap()
});
pub static RATE_LIMIT_ERR: LazyLock<String> = LazyLock::new(|| {
    serde_json::to_string(&ApiError {
        message: RATE_LIMIT_MSG.to_string(),
        r#type: Some("rate_limit_error".to_string()),
        param: None,
        code: Some("rate_limit_exceeded".to_string()),
    })
    .unwrap()
});
pub fn invalid_json_error(cause: &str) -> String {
    serde_json::to_string(&ApiError {
        message: format!("Invalid JSON input: {cause}"),
        r#type: Some("invalid_request_error".to_string()),
        param: None,
        code: None,
    })
    .unwrap()
}
pub fn model_unsupported(cause: &str) -> String {
    serde_json::to_string(&ApiError {
        message: format!("The model is not supported: {cause}"),
        r#type: Some("invalid_request_error".to_string()),
        param: None,
        code: None,
    })
    .unwrap()
}
