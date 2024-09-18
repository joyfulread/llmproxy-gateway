use auth::RandBytes;
use axum::{
    extract::{Query, State},
    response::{IntoResponse as _, Response},
    Json,
};
use endpoints::DB_DELETE_API_KEY;
use h2c_client::utils::AxumHttpClient;
use hyper::{Method, StatusCode};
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
            Method::DELETE,
            &DB_DELETE_API_KEY,
            &UpdateApiKeyDetails {
                id: &api_key.key,
                model_black_white_list: model_black_white_list.as_deref(),
                tag: req.tag.as_deref(),
            },
        )
        .await
}
