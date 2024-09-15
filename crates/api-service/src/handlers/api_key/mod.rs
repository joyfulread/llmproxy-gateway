use std::collections::HashSet;

use models_list::GPT_MODELS;
use serde::Deserialize;

pub mod create_api_key;
pub mod delete_api_key;
pub mod read_api_key;
pub mod update_api_key;

#[derive(Deserialize)]
pub struct ApiKeyQuery {
    api_key: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "t", content = "l")]
pub enum ModelBlackWhiteList<'a> {
    BlackList(
        #[serde(borrow)]
        #[serde(with = "serde_with::rust::sets_duplicate_value_is_error")]
        HashSet<&'a str>,
    ),
    WhiteList(
        #[serde(borrow)]
        #[serde(with = "serde_with::rust::sets_duplicate_value_is_error")]
        HashSet<&'a str>,
    ),
}

/// No duplicate keys allowed, further, all models
/// specified must exist within list.
pub fn validate_model_black_white_list(serialized: &str) -> bool {
    let Ok(black_white_list) = serde_json::from_str::<ModelBlackWhiteList>(serialized) else {
        return false;
    };
    let list = match black_white_list {
        ModelBlackWhiteList::BlackList(list) => list,
        ModelBlackWhiteList::WhiteList(list) => list,
    };
    for model in list {
        if !GPT_MODELS.contains(&model) {
            return false;
        }
    }
    true
}
