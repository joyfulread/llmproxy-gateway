use std::fmt::Display;

use serde::{Deserialize, Serialize};

#[derive(Deserialize, Hash, PartialEq, Eq, Serialize, Clone)]
pub struct OpenAiCredential {
    pub api_key: String,
    pub org_id: Option<String>,
    pub project_id: Option<String>,
}

impl Display for OpenAiCredential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_fmt(format_args!("{},", self.api_key))
    }
}

#[derive(Deserialize)]
pub struct RateLimitInfo {
    pub cred: OpenAiCredential,
    pub r_limit: u32,
    pub t_limit: u32,
    pub r_remain: u32,
    pub t_remain: u32,
    pub r_reset: u64,
    pub t_reset: u64,
}

impl Display for RateLimitInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_fmt(format_args!("api_key:{},", self.cred.api_key))?;
        f.write_fmt(format_args!("r_limit:{},", self.r_limit))?;
        f.write_fmt(format_args!("t_limit:{},", self.t_limit))?;
        f.write_fmt(format_args!("r_remain:{},", self.r_remain))?;
        f.write_fmt(format_args!("t_remain:{},", self.t_remain))?;
        f.write_fmt(format_args!("r_reset:{},", self.r_reset))?;
        f.write_fmt(format_args!("t_reset:{}", self.t_reset))
    }
}
