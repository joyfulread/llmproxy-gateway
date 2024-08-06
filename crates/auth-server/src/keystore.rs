use crate::{app::JTIBytes, tokens::REFRESH_TOKEN_VALID_FOR};

use redis::{aio::MultiplexedConnection, AsyncCommands, RedisError};
use reqwest::Url;
use std::time::Duration;

const REDIS_CONNECTION_TIMEOUT: Duration = Duration::from_secs(2);
const REDIS_RESPONSE_TIMEOUT: Duration = Duration::from_secs(1);

pub struct KeyStore {
    conn: MultiplexedConnection,
}

impl KeyStore {
    pub async fn new(redis_url: &Url) -> Result<Self, String> {
        let redis = redis::Client::open(redis_url.clone())
            .map_err(|e| format!("invalid redis url {}", e))?;
        let conn = redis
            .get_multiplexed_tokio_connection_with_response_timeouts(
                REDIS_CONNECTION_TIMEOUT,
                REDIS_RESPONSE_TIMEOUT,
            )
            .await
            .map_err(|e| format!("error connecting to redis {}", e))?;
        Ok(Self { conn })
    }

    /// Returns true if jti is inserted.
    pub async fn insert_jti(&self, jti: &JTIBytes) -> bool {
        let result: Result<(), RedisError> = self
            .conn
            .clone()
            .set_ex(jti, b"", REFRESH_TOKEN_VALID_FOR)
            .await;
        match result {
            Ok(_) => true,
            Err(e) => {
                log::warn!("error inserting jti to redis: {}", e);
                false
            }
        }
    }

    /// Returns true if jti is removed.
    pub async fn remove_jti(&self, jti: &JTIBytes) -> bool {
        let result: Result<(), RedisError> = self.conn.clone().del(jti).await;
        match result {
            Ok(_) => true,
            Err(e) => {
                log::warn!("error removing jti from redis: {}", e);
                false
            }
        }
    }

    /// Returns Some(true) if jti exists, Some(false) if not exists, None if error.
    pub async fn contains_jti(&self, jti: &JTIBytes) -> Option<bool> {
        let result: Result<bool, RedisError> = self.conn.clone().exists(jti).await;
        match result {
            Ok(exists) => Some(exists),
            Err(e) => {
                log::warn!("error checking jti in redis: {}", e);
                None
            }
        }
    }
}
