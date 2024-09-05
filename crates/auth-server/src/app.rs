use auth::redis::refresh_redis_key;
use keystore::KeyStore;
use rand::rngs::StdRng;
use std::sync::{Arc, Mutex};

use crate::tokens::new_refresh_token;
use crate::CONF;

#[derive(Clone)]
pub struct AuthApp {
    pub key_store: Arc<KeyStore>,
    pub rng: Arc<Mutex<StdRng>>,
}

impl AuthApp {
    pub async fn new_refresh_token(&self, sub: u64) -> Option<String> {
        let gen_result = new_refresh_token(sub, &mut self.rng.lock().unwrap());
        match gen_result {
            Ok((token, claims, jti_bytes)) => {
                // write new token to key store
                if !self
                    .key_store
                    .zadd_ex_limit_rm_min(
                        &refresh_redis_key(sub),
                        claims.exp,
                        &jti_bytes,
                        CONF.refresh_token_valid_for_secs,
                        CONF.max_refresh_token_per_user,
                    )
                    .await
                {
                    return None;
                }
                Some(token)
            }
            Err(e) => {
                log::error!(
                    "Failed to create refresh token (should NEVER happen): {}",
                    e
                );
                None
            }
        }
    }
}
