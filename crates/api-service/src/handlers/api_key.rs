use rust_decimal::Decimal;
use std::collections::HashSet;

use axum::{
    extract::State,
    http::HeaderValue,
    response::{IntoResponse, Response},
    Json,
};
use endpoints::{DB_CREATE_API_KEY, DB_CREATE_SUB_API_KEY};
use hyper::{header::CONTENT_TYPE, Method, Request, StatusCode, Uri};
use serde::{Deserialize, Serialize};

use crate::{auth_middleware::UserId, AppState, API_KEY_SECRET};

#[derive(Deserialize, Serialize)]
pub struct CreateApiKeyParams {
    model_black_white_list: Option<ModelBlackWhiteList>,
    name: Option<String>,
    /// use null for main key
    initial_credit: Option<Decimal>,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "t", content = "l")]
pub enum ModelBlackWhiteList {
    BlackList(#[serde(with = "serde_with::rust::sets_duplicate_value_is_error")] HashSet<String>),
    WhiteList(#[serde(with = "serde_with::rust::sets_duplicate_value_is_error")] HashSet<String>),
}

#[derive(Serialize)]
pub struct CreateApiKey<'a> {
    id: &'a [u8],
    full_key: &'a str,
    user_id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    model_black_white_list: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
}

#[derive(Serialize)]
pub struct CreateSubApiKey<'a> {
    id: &'a [u8],
    full_key: &'a str,
    user_id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    model_black_white_list: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
    initial_credit: Decimal,
}

pub async fn create_api_key(
    State(app): State<AppState>,
    UserId(user_id): UserId,
    Json(params): Json<CreateApiKeyParams>,
) -> Response {
    let api_key = API_KEY_SECRET.new_api_key(&mut rand::thread_rng());
    let model_black_white_list = params
        .model_black_white_list
        .and_then(|l| serde_json::to_string(&l).ok());
    if let Some(initial_credit) = params.initial_credit {
        if initial_credit.is_sign_negative() {
            return StatusCode::BAD_REQUEST.into_response();
        }
        make_db_request_json(
            &app,
            Method::POST,
            &DB_CREATE_SUB_API_KEY,
            &CreateSubApiKey {
                id: &api_key.key,
                full_key: &api_key.full_key,
                user_id,
                model_black_white_list: model_black_white_list.as_deref(),
                name: params.name.as_deref(),
                initial_credit,
            },
        )
        .await
    } else {
        make_db_request_json(
            &app,
            Method::POST,
            &DB_CREATE_API_KEY,
            &CreateApiKey {
                id: &api_key.key,
                full_key: &api_key.full_key,
                user_id,
                model_black_white_list: model_black_white_list.as_deref(),
                name: params.name.as_deref(),
            },
        )
        .await
    }
}

async fn make_db_request_json<S: Serialize>(
    app: &AppState,
    method: Method,
    endpoint: &Uri,
    data: &S,
) -> Response {
    let Ok(body) = serde_json::to_string(data) else {
        log::error!("error serializing json");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Ok(req) = Request::builder()
        .uri(endpoint)
        .method(method)
        .header(
            CONTENT_TYPE,
            HeaderValue::from_static(mime::APPLICATION_JSON.as_ref()),
        )
        .body(body.into())
    else {
        log::error!("error building request");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let rsp = match app.db_client.request(req).await {
        Ok(rsp) => rsp,
        Err(e) => {
            log::error!("error making request {}", e);
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    rsp.into_response()
}
