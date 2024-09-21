use auth::RandBytes;
use axum::{
    extract::{Query, State},
    response::{IntoResponse as _, Response},
    Json,
};
use endpoints::{DB_TOPUP_SUB_API_KEY, DB_UPDATE_API_KEY_DETAILS};
use h2c_client::utils::AxumHttpClient;
use hyper::{Method, StatusCode};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::{auth_middleware::UserId, AppState, API_KEY_SECRET};

use super::{validate_model_black_white_list, ApiKeyQuery, ModelBlackWhiteList};

#[derive(Deserialize)]
pub struct UpdateApiKeyDetailsRequest {
    model_black_white_list: Option<ModelBlackWhiteList>,
    tag: Option<String>,
}

#[derive(Serialize)]
pub struct UpdateApiKeyDetails<'a> {
    id: &'a RandBytes,
    model_black_white_list: Option<&'a str>,
    tag: Option<&'a str>,
}

pub async fn update_api_key(
    State(app): State<AppState>,
    UserId(user_id): UserId,
    Query(key): Query<ApiKeyQuery>,
    Json(req): Json<UpdateApiKeyDetailsRequest>,
) -> Response {
    let model_black_white_list = match req.model_black_white_list {
        Some(ref bwl) => {
            let Some(bwl) = validate_model_black_white_list(bwl) else {
                return StatusCode::BAD_REQUEST.into_response();
            };
            Some(bwl)
        }
        None => None,
    };

    let Some(full_key) = key.api_key else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    let Ok(api_key) = API_KEY_SECRET.verify(user_id, &full_key) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    app.db_client
        .request_json(
            Method::PUT,
            &DB_UPDATE_API_KEY_DETAILS,
            &UpdateApiKeyDetails {
                id: &api_key.key,
                model_black_white_list: model_black_white_list.as_deref(),
                tag: req.tag.as_deref(),
            },
        )
        .await
}

#[derive(Serialize)]
pub struct TopupSubApiKey<'a> {
    user_id: u32,
    api_key_id: &'a RandBytes,
    amount: Decimal,
}

pub async fn topup_api_key(
    State(app): State<AppState>,
    UserId(user_id): UserId,
    Query(key): Query<ApiKeyQuery>,
    amount: String,
) -> Response {
    let Ok(amount) = Decimal::from_str_exact(&amount) else {
        return StatusCode::BAD_REQUEST.into_response();
    };

    if !amount.is_sign_positive() {
        return StatusCode::BAD_REQUEST.into_response();
    }

    let Some(full_key) = key.api_key else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    let Ok(api_key) = API_KEY_SECRET.verify(user_id, &full_key) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    app.db_client
        .request_json(
            Method::PUT,
            &DB_TOPUP_SUB_API_KEY,
            &TopupSubApiKey {
                user_id,
                api_key_id: &api_key.key,
                amount,
            },
        )
        .await
}
