use std::sync::LazyLock;

use keystore::KeyStore;
use policy::rate_limit::RateLimitPolicy;
use redis::Script;

pub struct MinuteDayRateLimiter<'a>(pub &'a KeyStore);

pub const STATUS_OK: i32 = 0;
pub const STATUS_MINUTE_LIMIT_EXCEEDED: i32 = -1;
pub const STATUS_DAY_LIMIT_EXCEEDED: i32 = -2;

pub enum Exceeded {
    Not,
    Minute,
    Day,
}

pub struct MinuteDayRateLimit {
    pub exceeded: Exceeded,
    pub rpm_remaining: i32,
    pub tpm_remaining: i32,
    pub ipm_remaining: i32,
    pub rpd_remaining: i32,
    pub tpd_remaining: i32,
    pub ipd_remaining: i32,
    pub reset_time: u32,
}

impl MinuteDayRateLimiter<'_> {
    /// Creates a new minute day rate limiter.
    pub async fn observe(
        &self,
        limit_key: &[u8],
        policy: &RateLimitPolicy,
        token_count: u32,
        image_count: u32,
    ) -> Result<MinuteDayRateLimit, String> {
        const LUA_SCRIPT: &str = include_str!("minute_day_rate_limiter.lua");
        static SCRIPT: LazyLock<Script> = LazyLock::new(|| Script::new(LUA_SCRIPT));
        type LimitKeyPolicyTokenImageCount = (i32, i32, i32, i32, i32, i32, i32, u32);

        let result: Result<LimitKeyPolicyTokenImageCount, _> = SCRIPT
            .key(limit_key)
            .arg(policy.rpm)
            .arg(policy.tpm)
            .arg(policy.ipm)
            .arg(policy.rpd)
            .arg(policy.tpd)
            .arg(policy.ipd)
            .arg(token_count)
            .arg(image_count)
            .invoke_async(&mut self.0.inner().clone())
            .await;

        let (
            rate_limit_exceeded,
            rpm_remaining,
            tpm_remaining,
            ipm_remaining,
            rpd_remaining,
            tpd_remaining,
            ipd_remaining,
            reset_time,
        ) = match result {
            Ok(result) => result,
            Err(e) => {
                return Err(format!("redis minute day rate limiter error {e}"));
            }
        };

        let exceeded = match rate_limit_exceeded {
            STATUS_OK => Exceeded::Not,
            STATUS_MINUTE_LIMIT_EXCEEDED => Exceeded::Minute,
            STATUS_DAY_LIMIT_EXCEEDED => Exceeded::Day,
            _ => return Err("unknown rate limit status".to_string()),
        };

        Ok(MinuteDayRateLimit {
            exceeded,
            rpm_remaining,
            tpm_remaining,
            ipm_remaining,
            rpd_remaining,
            tpd_remaining,
            ipd_remaining,
            reset_time,
        })
    }
}
