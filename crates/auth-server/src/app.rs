use auth::redis::{refresh_redis_key, signin_redis_key};
use auth::RandBytes;
use axum::response::{IntoResponse, Response};
use hyper::StatusCode;
use keystore::KeyStore;

use crate::tokens::{new_access_token, new_refresh_token};
use crate::CONF;

#[derive(Clone)]
pub struct AuthApp {
    pub key_store: KeyStore,
}

impl AuthApp {
    pub async fn gen_refresh_token(&self, sub: u32) -> Result<String, Response> {
        let gen_result = new_refresh_token(sub, &mut rand::thread_rng());
        let (token, claims, jti_bytes) = match gen_result {
            Ok(gen_result) => gen_result,
            Err(e) => {
                log::error!(
                    "Failed to create refresh token (should NEVER happen): {}",
                    e
                );
                return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
            }
        };
        self.write_new_token_to_store(sub, claims.exp, &jti_bytes)
            .await?;
        Ok(token)
    }

    async fn write_new_token_to_store(
        &self,
        sub: u32,
        exp: u64,
        jti_bytes: &[u8; 32],
    ) -> Result<(), Response> {
        if !self
            .key_store
            .zadd_ex_limit_rm_min(
                &refresh_redis_key(sub),
                exp,
                &jti_bytes,
                CONF.refresh_token_valid_for_secs,
                CONF.max_refresh_token_per_user,
            )
            .await
        {
            return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
        }
        Ok(())
    }

    pub async fn check_signin_code_exists(&self, signin_code: &RandBytes) -> Result<(), Response> {
        if !self.key_store.del(&signin_redis_key(signin_code)).await {
            return Err(StatusCode::UNAUTHORIZED.into_response());
        }
        Ok(())
    }

    pub async fn check_refresh_token_and_remove(
        &self,
        sub: u32,
        jti_bytes: &RandBytes,
    ) -> Result<(), Response> {
        if !self
            .key_store
            .zrem(&refresh_redis_key(sub), &jti_bytes)
            .await
        {
            return Err(StatusCode::UNAUTHORIZED.into_response());
        }
        Ok(())
    }

    pub async fn check_refresh_token_exists(
        &self,
        sub: u32,
        jti_bytes: &RandBytes,
    ) -> Result<(), Response> {
        if self
            .key_store
            .zscore(&refresh_redis_key(sub), &jti_bytes)
            .await
            .is_none()
        {
            return Err(StatusCode::UNAUTHORIZED.into_response());
        }
        Ok(())
    }

    pub fn gen_access_token(sub: u32) -> Result<String, Response> {
        match new_access_token(sub) {
            Err(e) => {
                log::error!("error generating new access token {e}");
                Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
            }
            Ok(token) => Ok(token),
        }
    }
}
