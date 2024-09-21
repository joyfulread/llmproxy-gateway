mod c;
mod r;

pub(crate) use c::*;
pub use r::*;

use serde::Deserialize;

use crate::apikey::ApiKeyId;

#[derive(Deserialize)]
pub struct ApiKeyInfo {
    pub key: ApiKeyId,
    pub user_id: u32,
    pub is_sub_key: bool,
}
