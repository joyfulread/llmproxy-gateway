use axum::{
    extract::State,
    response::{IntoResponse, Response},
    Json,
};
use hyper::StatusCode;
use openai_apikey_manager::RateLimitInfo;

use crate::apikey_queue::ApiKeyQueue;

pub async fn update_rate_limit(
    State(queue): State<ApiKeyQueue>,
    Json(rate_limit_info): Json<RateLimitInfo>,
) -> impl IntoResponse {
    if let Err(e) = queue.on_ratelimit_update(rate_limit_info) {
        log::error!("error updating rate limit: {}", e);
        StatusCode::NOT_FOUND
    } else {
        StatusCode::OK
    }
}

pub async fn get_api_key(State(queue): State<ApiKeyQueue>, model: String) -> Response {
    if let Some(cred) = queue.get_api_key(&model) {
        (StatusCode::OK, Json(cred)).into_response()
    } else {
        log::error!("no api key available");
        StatusCode::NOT_FOUND.into_response()
    }
}
