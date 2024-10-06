use axum::{
    extract::State,
    response::{IntoResponse, Response},
    Json,
};
use hyper::StatusCode;
use openai_apikey_manager::{GetApiKeyRequest, RateLimitInfo};

use crate::{App, DEFAULT_KEY_REUSE_PERIOD};

pub async fn update_rate_limit(
    State(app): State<App>,
    Json(rate_limit_info): Json<RateLimitInfo>,
) -> impl IntoResponse {
    if let Err(e) = app.key_queue.on_ratelimit_update(rate_limit_info) {
        log::error!("error updating rate limit: {}", e);
        StatusCode::NOT_FOUND
    } else {
        StatusCode::OK
    }
}

pub async fn get_api_key(State(app): State<App>, Json(req): Json<GetApiKeyRequest>) -> Response {
    if let Some(cred) = app.key_queue.get_api_key(&req.model) {
        if let Some(memorized_key) = app
            .memorized_key(req.api_key_id, &cred.api_key, DEFAULT_KEY_REUSE_PERIOD)
            .await
        {
            (StatusCode::OK, Json(memorized_key)).into_response()
        } else {
            (StatusCode::OK, Json(cred)).into_response()
        }
    } else {
        log::error!("no api key available");
        StatusCode::NOT_FOUND.into_response()
    }
}
