//! We trace which key is used by a user, to better utilize token caching.

use std::sync::LazyLock;

use openai_apikey_manager::OpenAiCredential;
use redis::Script;

use crate::App;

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
        openai_key: &str,
        expiry_secs: u64,
    ) -> Option<OpenAiCredential> {
        static GET_SET_EX: LazyLock<Script> = LazyLock::new(|| Script::new(SCRIPT));
        let key_found_result: Result<Option<String>, _> = GET_SET_EX
            .key(&user_key)
            .arg(openai_key)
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
        serde_json::from_str(&key_json).ok()
    }
}
