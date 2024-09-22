mod c;
mod d;
mod r;
mod u;

pub use c::*;
pub use d::*;
pub(crate) use r::*;
pub use u::*;

use crate::apikey::ApiKeyId;
use serde::Deserialize;

#[derive(Deserialize)]
pub enum CreditType {
    Main(u32),
    SubApiKey(ApiKeyId),
}
