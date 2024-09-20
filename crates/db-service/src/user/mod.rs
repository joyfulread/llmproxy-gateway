mod c;
mod r;

pub use c::*;
pub use r::*;
use serde::Deserialize;

#[derive(Deserialize)]
pub struct AccountBodyOwned {
    pub email: String,
    pub password: String,
}
