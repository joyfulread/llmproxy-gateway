use auth::{api_key::ApiKeyInfo, RandBytes};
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

// queries

#[derive(Deserialize)]
pub struct UpdateApiKeyDetailsQuery {
    model_black_white_list: Option<ModelBlackWhiteList>,
    tag: Option<String>,
}

// db-queries

#[derive(Serialize)]
pub struct UpdateApiKeyDetailsQueryDB<'a> {
    id: &'a RandBytes,
    model_black_white_list: Option<&'a str>,
    tag: Option<&'a str>,
}

#[derive(Serialize)]
pub struct TopupSubApiKeyQueryDB<'a> {
    user_id: u32,
    api_key_id: &'a RandBytes,
    amount: Decimal,
}

// handlers

pub async fn update_api_key(
    State(app): State<AppState>,
    UserId(user_id): UserId,
    Query(key): Query<ApiKeyQuery>,
    Json(req): Json<UpdateApiKeyDetailsQuery>,
) -> Result<Response, Response> {
    let api_key = check_api_key(key, user_id)?;
    let model_black_white_list = validate_model_black_white_list(&req.model_black_white_list)?;
    let response = app
        .db_client
        .request_json(
            Method::PUT,
            &DB_UPDATE_API_KEY_DETAILS,
            &UpdateApiKeyDetailsQueryDB {
                id: &api_key.key,
                model_black_white_list: model_black_white_list.as_deref(),
                tag: req.tag.as_deref(),
            },
        )
        .await;
    Ok(response)
}

pub async fn topup_api_key(
    State(app): State<AppState>,
    UserId(user_id): UserId,
    Query(key): Query<ApiKeyQuery>,
    amount: String,
) -> Result<Response, Response> {
    let api_key = check_api_key(key, user_id)?;
    let amount = check_amount(amount)?;
    let response = app
        .db_client
        .request_json(
            Method::PUT,
            &DB_TOPUP_SUB_API_KEY,
            &TopupSubApiKeyQueryDB {
                user_id,
                api_key_id: &api_key.key,
                amount,
            },
        )
        .await;
    Ok(response)
}

// utils

fn check_api_key(key: ApiKeyQuery, user_id: u32) -> Result<ApiKeyInfo, Response> {
    let Some(full_key) = key.api_key else {
        return Err(StatusCode::UNAUTHORIZED.into_response());
    };
    let Ok(api_key) = API_KEY_SECRET.verify(user_id, &full_key) else {
        return Err(StatusCode::UNAUTHORIZED.into_response());
    };
    Ok(api_key)
}

fn check_amount(amount: String) -> Result<Decimal, Response> {
    let Ok(amount) = Decimal::from_str_exact(&amount) else {
        return Err(StatusCode::BAD_REQUEST.into_response());
    };
    if !amount.is_sign_positive() {
        return Err(StatusCode::BAD_REQUEST.into_response());
    }
    Ok(amount)
}
