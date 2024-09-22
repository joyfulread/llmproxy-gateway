use std::sync::LazyLock;

use keystore::KeyStore;
use redis::Script;

/// 2 minutes (we expire count after 2 minutes,
/// assuming that no requests will take longer than that)
pub const DEFAULT_CONCURRENCY_TTL: u32 = 120;
static START_SCRIPT: LazyLock<Script> = LazyLock::new(|| Script::new(START_LUA));
static END_SCRIPT: LazyLock<Script> = LazyLock::new(|| Script::new(END_LUA));

pub struct ConcurrencyLimiter<'a>(pub &'a KeyStore);

#[inline]
fn concurrency_key(limit_key: &[u8]) -> Vec<u8> {
    let mut key = Vec::with_capacity(limit_key.len() + 12);
    key.extend_from_slice(b"concurrency:");
    key.extend_from_slice(limit_key);
    key
}

impl ConcurrencyLimiter<'_> {
    /// If the limit exceeds, returns false.
    pub async fn start(
        &self,
        limit_key: &[u8],
        limit: u32,
        ttl: u32,
    ) -> Result<bool, &'static str> {
        println!("debug: concurrency_key: {:?}", concurrency_key(limit_key));
        println!("debug: limit: {}", limit);
        println!("debug: ttl: {}", ttl);
        let result: Result<bool, _> = START_SCRIPT
            .key(concurrency_key(limit_key))
            .arg(limit)
            .arg(ttl)
            .invoke_async(&mut self.0.inner().clone())
            .await;

        match result {
            Err(e) => {
                log::error!("Error while executing rate limiter script: {}", e);
                Err("Error while executing rate limiter script")
            }
            Ok(ok) => Ok(ok),
        }
    }

    pub async fn end(&self, limit_key: &[u8]) -> Result<(), &'static str> {
        let result: Result<(), _> = END_SCRIPT
            .key(concurrency_key(limit_key))
            .invoke_async(&mut self.0.inner().clone())
            .await;

        match result {
            Err(e) => {
                log::error!("Error while executing rate limiter script: {}", e);
                Err("Error while executing rate limiter script")
            }
            Ok(ok) => Ok(ok),
        }
    }
}

const START_LUA: &str = r#"
local count_key = KEYS[1]
local concurrency_limit = tonumber(ARGV[1])
local ttl = tonumber(ARGV[2])

local current_count = tonumber(redis.call('GET', count_key)) or 0

if current_count < concurrency_limit then
    redis.call('INCR', count_key)
    redis.call('EXPIRE', count_key, ttl)
    return true
else
    return false
end
"#;

const END_LUA: &str = r#"
-- Lua script for end function
local count_key = KEYS[1]

local new_count = tonumber(redis.call('DECR', count_key))

if new_count <= 0 then
    redis.call('DEL', count_key)
end
"#;
