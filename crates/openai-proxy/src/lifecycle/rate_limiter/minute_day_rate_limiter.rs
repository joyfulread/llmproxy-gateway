use std::sync::LazyLock;

use keystore::KeyStore;
use redis::Script;

pub struct MinuteDayRateLimiter(KeyStore);

pub struct MinuteDayRateLimit {
    exceeded: bool,
    minute_remaining: i32,
    day_remaining: i32,
    minute_reset: u32,
    day_reset: u32,
}

impl MinuteDayRateLimiter {
    /// Creates a new minute day rate limiter.
    pub async fn observe(
        &self,
        minute_key: Vec<u8>,
        day_key: Vec<u8>,
        minute_limit: u32,
        day_limit: u32,
        increment: u32,
    ) -> Option<MinuteDayRateLimit> {
        const LUA_SCRIPT: &str = include_str!("minute_day_rate_limiter.lua");
        static SCRIPT: LazyLock<Script> = LazyLock::new(|| Script::new(LUA_SCRIPT));

        let result: Result<(i32, i32, i32, u32, u32), _> = SCRIPT
            .key(minute_key)
            .key(day_key)
            .arg(minute_limit)
            .arg(day_limit)
            .arg(increment)
            .invoke_async(&mut self.0.inner().clone())
            .await;

        let (rate_limit_exceeded, minute_remaining, day_remaining, minute_reset, day_reset) =
            match result {
                Ok(result) => result,
                Err(e) => {
                    log::error!("redis minute day rate limiter error {e}");
                    return None;
                }
            };

        Some(MinuteDayRateLimit {
            exceeded: rate_limit_exceeded != 0,
            minute_remaining,
            day_remaining,
            minute_reset,
            day_reset,
        })
    }
}
