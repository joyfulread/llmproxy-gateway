//! We trace which key is used by a user, to better utilize token caching.

use std::sync::LazyLock;

use openai_apikey_manager::OpenAiCredential;
use redis::Script;

use crate::App;

static KEY_TRACE_PREFIX: &[u8] = b"keytrace";

#[inline]
fn key_trace_redis_key(code: [u8; 32]) -> [u8; 40] {
    let mut key = [0u8; 40];
    key[0] = KEY_TRACE_PREFIX[0];
    key[1] = KEY_TRACE_PREFIX[1];
    key[2] = KEY_TRACE_PREFIX[2];
    key[3] = KEY_TRACE_PREFIX[3];
    key[4] = KEY_TRACE_PREFIX[4];
    key[5] = KEY_TRACE_PREFIX[5];
    key[6] = KEY_TRACE_PREFIX[6];
    key[7] = KEY_TRACE_PREFIX[7];
    key[8..].copy_from_slice(&code);
    key
}

const SCRIPT: &str = r#"
local key = KEYS[1]
local value = ARGV[1]
local exp = tonumber(ARGV[2])

local currentValue = redis.call("GET", key)

if currentValue then
    return currentValue
else
    redis.call("SET", key, value, "EX", exp)
    return nil
end
"#;

impl App {
    pub(crate) async fn memorized_key(
        &self,
        user_key: [u8; 32],
        openai_cred: &OpenAiCredential,
        expiry_secs: u64,
    ) -> Option<OpenAiCredential> {
        static GET_SET_EX: LazyLock<Script> = LazyLock::new(|| Script::new(SCRIPT));
        let Ok(openai_cred) = serde_json::to_string(openai_cred) else {
            log::error!("failed to serialize openai_cred");
            return None;
        };
        let key_found_result: Result<Option<String>, _> = GET_SET_EX
            .key(&key_trace_redis_key(user_key))
            .arg(openai_cred)
            .arg(expiry_secs)
            .invoke_async(&mut self.redis.inner().clone())
            .await;
        let key_json = match key_found_result {
            Ok(Some(key)) => key,
            Ok(None) => return None,
            Err(e) => {
                log::error!("redis error: {}", e);
                return None;
            }
        };
        match serde_json::from_str(&key_json) {
            Ok(cred) => Some(cred),
            Err(e) => {
                log::error!("failed to deserialize key: {}", e);
                None
            }
        }
    }
}
