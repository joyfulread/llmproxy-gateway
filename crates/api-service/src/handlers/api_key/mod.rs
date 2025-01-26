use std::collections::HashSet;

use axum::response::{IntoResponse, Response};
use hyper::StatusCode;
use models_list::GPT_MODELS;
use serde::{Deserialize, Serialize};

pub mod create_api_key;
pub mod delete_api_key;
pub mod read_api_key;
pub mod update_api_key;

pub use create_api_key::*;
pub use delete_api_key::*;
pub use read_api_key::*;
pub use update_api_key::*;

#[derive(Deserialize)]
pub struct ApiKeyQuery {
    api_key: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "t", content = "l")]
pub enum ModelBlackWhiteList {
    BlackList(#[serde(with = "serde_with::rust::sets_duplicate_value_is_error")] HashSet<String>),
    WhiteList(#[serde(with = "serde_with::rust::sets_duplicate_value_is_error")] HashSet<String>),
}

/// No duplicate keys allowed, further, all models
/// specified must exist within list.
///
/// Returns None if invalid.
pub fn validate_model_black_white_list(
    black_white_list: &Option<ModelBlackWhiteList>,
) -> Result<Option<String>, Response> {
    let Some(black_white_list) = black_white_list else {
        return Ok(None);
    };
    let list = match black_white_list {
        ModelBlackWhiteList::BlackList(list) => list,
        ModelBlackWhiteList::WhiteList(list) => list,
    };
    for model in list {
        if !GPT_MODELS.contains(&model.as_str()) {
            return Err(invalid_black_white_list_response());
        }
    }
    match serde_json::to_string(black_white_list) {
        Ok(bwl_string) => Ok(Some(bwl_string)),
        Err(_) => Err(invalid_black_white_list_response()),
    }
}

fn invalid_black_white_list_response() -> Response {
    (StatusCode::BAD_REQUEST, "invalid black_white_list").into_response()
}
