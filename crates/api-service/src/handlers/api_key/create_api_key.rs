use rust_decimal::Decimal;

use axum::{
    extract::State,
    response::{IntoResponse, Response},
    Json,
};
use endpoints::{DB_CREATE_API_KEY, DB_CREATE_SUB_API_KEY};
use h2c_client::utils::AxumHttpClient as _;
use hyper::{Method, StatusCode};
use serde::{Deserialize, Serialize};

use crate::{auth_middleware::UserId, AppState, API_KEY_SECRET};

use super::{validate_model_black_white_list, ModelBlackWhiteList};

// queries

#[derive(Deserialize, Serialize)]
pub struct CreateApiKeyQuery {
    model_black_white_list: Option<ModelBlackWhiteList>,
    tag: Option<String>,
    /// use null for main key
    initial_credit: Option<Decimal>,
}

// db-queries

#[derive(Serialize)]
pub struct CreateApiKeyQueryDB<'a> {
    id: &'a [u8],
    full_key: &'a str,
    user_id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    model_black_white_list: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tag: Option<&'a str>,
}

#[derive(Serialize)]
pub struct CreateSubApiKeyQueryDB<'a> {
    id: &'a [u8],
    full_key: &'a str,
    user_id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    model_black_white_list: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tag: Option<&'a str>,
    initial_credit: Decimal,
}

// handlers

pub async fn create_api_key(
    State(app): State<AppState>,
    UserId(user_id): UserId,
    Json(params): Json<CreateApiKeyQuery>,
) -> Result<Response, Response> {
    if let Some(initial_credit) = params.initial_credit {
        create_sub_api_key(&app, user_id, &params, initial_credit).await
    } else {
        create_main_api_key(&app, user_id, &params).await
    }
}

// utils

async fn create_main_api_key(
    app: &AppState,
    user_id: u32,
    params: &CreateApiKeyQuery,
) -> Result<Response, Response> {
    let model_black_white_list = validate_model_black_white_list(&params.model_black_white_list)?;
    let api_key = API_KEY_SECRET.new_main_api_key(user_id, &mut rand::thread_rng());
    let response = app
        .db_client
        .request_json(
            Method::POST,
            &DB_CREATE_API_KEY,
            &CreateApiKeyQueryDB {
                id: &api_key.key,
                full_key: &api_key.full_key,
                user_id,
                model_black_white_list: model_black_white_list.as_deref(),
                tag: params.tag.as_deref(),
            },
        )
        .await;
    if response.status().is_success() {
        Ok((response.status(), api_key.full_key).into_response())
    } else {
        Err(response)
    }
}

async fn create_sub_api_key(
    app: &AppState,
    user_id: u32,
    params: &CreateApiKeyQuery,
    initial_credit: Decimal,
) -> Result<Response, Response> {
    if initial_credit.is_sign_negative() {
        return Err((StatusCode::BAD_REQUEST, "got negative initial credit").into_response());
    }
    let model_black_white_list = validate_model_black_white_list(&params.model_black_white_list)?;
    let api_key = API_KEY_SECRET.new_sub_api_key(user_id, &mut rand::thread_rng());
    let response = app
        .db_client
        .request_json(
            Method::POST,
            &DB_CREATE_SUB_API_KEY,
            &CreateSubApiKeyQueryDB {
                id: &api_key.key,
                full_key: &api_key.full_key,
                user_id,
                model_black_white_list: model_black_white_list.as_deref(),
                tag: params.tag.as_deref(),
                initial_credit,
            },
        )
        .await;
    if response.status().is_success() {
        Ok((response.status(), api_key.full_key).into_response())
    } else {
        Err(response)
    }
}
