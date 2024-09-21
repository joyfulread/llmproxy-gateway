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

#[derive(Deserialize, Serialize)]
pub struct CreateApiKeyParams {
    model_black_white_list: Option<ModelBlackWhiteList>,
    tag: Option<String>,
    /// use null for main key
    initial_credit: Option<Decimal>,
}

#[derive(Serialize)]
pub struct CreateApiKey<'a> {
    id: &'a [u8],
    full_key: &'a str,
    user_id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    model_black_white_list: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tag: Option<&'a str>,
}

#[derive(Serialize)]
pub struct CreateSubApiKey<'a> {
    id: &'a [u8],
    full_key: &'a str,
    user_id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    model_black_white_list: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tag: Option<&'a str>,
    initial_credit: Decimal,
}

pub async fn create_api_key(
    State(app): State<AppState>,
    UserId(user_id): UserId,
    Json(params): Json<CreateApiKeyParams>,
) -> Response {
    let model_black_white_list = match params.model_black_white_list {
        Some(ref bwl) => {
            let Some(bwl) = validate_model_black_white_list(bwl) else {
                return StatusCode::BAD_REQUEST.into_response();
            };
            Some(bwl)
        }
        None => None,
    };
    if let Some(initial_credit) = params.initial_credit {
        if initial_credit.is_sign_negative() {
            return StatusCode::BAD_REQUEST.into_response();
        }
        let api_key = API_KEY_SECRET.new_sub_api_key(user_id, &mut rand::thread_rng());
        let response = app
            .db_client
            .request_json(
                Method::POST,
                &DB_CREATE_SUB_API_KEY,
                &CreateSubApiKey {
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
            (response.status(), api_key.full_key).into_response()
        } else {
            response
        }
    } else {
        let api_key = API_KEY_SECRET.new_main_api_key(user_id, &mut rand::thread_rng());
        let response = app
            .db_client
            .request_json(
                Method::POST,
                &DB_CREATE_API_KEY,
                &CreateApiKey {
                    id: &api_key.key,
                    full_key: &api_key.full_key,
                    user_id,
                    model_black_white_list: model_black_white_list.as_deref(),
                    tag: params.tag.as_deref(),
                },
            )
            .await;
        if response.status().is_success() {
            (response.status(), api_key.full_key).into_response()
        } else {
            response
        }
    }
}
