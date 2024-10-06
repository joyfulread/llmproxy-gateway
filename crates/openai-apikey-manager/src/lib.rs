use std::{fmt::Display, time::Duration};

use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
pub struct GetApiKeyRequest {
    pub api_key_id: [u8; 32],
    pub model: String,
}

#[derive(Serialize)]
pub struct GetApiKeyRequestSerialize<'a> {
    pub api_key_id: &'a [u8; 32],
    pub model: &'a str,
}

#[derive(Deserialize, Hash, PartialEq, Eq, Serialize, Debug, Clone)]
pub struct OpenAiCredential {
    pub api_key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub org_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
}

impl Display for OpenAiCredential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_fmt(format_args!("{},", self.api_key))
    }
}

#[derive(Deserialize)]
pub struct RateLimitInfo {
    pub model: String,
    pub cred: OpenAiCredential,
    pub r_limit: u32,
    pub t_limit: u32,
    pub r_remain: u32,
    pub t_remain: u32,
    pub r_reset: Duration,
    pub t_reset: Duration,
}

impl Display for RateLimitInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_fmt(format_args!("model:{},", self.model))?;
        f.write_fmt(format_args!("api_key:{},", self.cred.api_key))?;
        f.write_fmt(format_args!("r_limit:{},", self.r_limit))?;
        f.write_fmt(format_args!("t_limit:{},", self.t_limit))?;
        f.write_fmt(format_args!("r_remain:{},", self.r_remain))?;
        f.write_fmt(format_args!("t_remain:{},", self.t_remain))?;
        f.write_fmt(format_args!("r_reset:{},", self.r_reset.as_secs()))?;
        f.write_fmt(format_args!("t_reset:{}", self.t_reset.as_secs()))
    }
}
