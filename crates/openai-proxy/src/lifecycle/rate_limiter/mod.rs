//! This module provides rate limit for
//! RPD, RPM, TPD, TPM, IPM, IPD

mod minute_day_rate_limiter;

pub use minute_day_rate_limiter::*;

pub enum RateLimitType {
    RPM,
    TPM,
    IPM,
    RPD,
    TPD,
    IPD,
}

impl RateLimitType {
    #[inline]
    fn as_str(&self) -> &'static str {
        match self {
            RateLimitType::RPM => ":RPM:",
            RateLimitType::TPM => ":TPM:",
            RateLimitType::IPM => ":IPM:",
            RateLimitType::RPD => ":RPD:",
            RateLimitType::TPD => ":TPD:",
            RateLimitType::IPD => ":IPD:",
        }
    }
}

#[inline]
pub fn limit_key(
    model_category: &str,
    rate_limit_type: RateLimitType,
    limit_key: &[u8], // user_id.to_be_bytes() or api_key_id
) -> Vec<u8> {
    let mut key = Vec::with_capacity(model_category.len() + 5 + limit_key.len());
    key.extend_from_slice(model_category.as_bytes());
    key.extend_from_slice(rate_limit_type.as_str().as_bytes());
    key.extend_from_slice(limit_key);
    key
}
