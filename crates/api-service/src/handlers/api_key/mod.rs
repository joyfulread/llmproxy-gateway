use std::collections::HashSet;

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
pub fn validate_model_black_white_list(black_white_list: &ModelBlackWhiteList) -> Option<String> {
    let list = match black_white_list {
        ModelBlackWhiteList::BlackList(list) => list,
        ModelBlackWhiteList::WhiteList(list) => list,
    };
    for model in list {
        if !GPT_MODELS.contains(&model.as_str()) {
            return None;
        }
    }
    serde_json::to_string(black_white_list).ok()
}
