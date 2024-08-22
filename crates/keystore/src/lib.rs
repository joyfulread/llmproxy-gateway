use hyper::Uri;
use redis::{aio::MultiplexedConnection, AsyncCommands, RedisError, ToRedisArgs};
use std::{collections::HashMap, time::Duration};

const REDIS_CONNECTION_TIMEOUT: Duration = Duration::from_secs(2);
const REDIS_RESPONSE_TIMEOUT: Duration = Duration::from_secs(1);

pub struct KeyStore {
    conn: MultiplexedConnection,
}

pub fn make_key(prefix: &'static [u8], key: &[u8]) -> Vec<u8> {
    let mut token_key = Vec::with_capacity(prefix.len() + key.len());
    token_key.extend_from_slice(prefix);
    token_key.extend_from_slice(key);
    token_key
}

impl KeyStore {
    pub async fn new(redis_url: &Uri) -> Result<Self, String> {
        let redis = redis::Client::open(redis_url.to_string())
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

    /// Returns true if key is inserted.
    pub async fn set_ex<T: ToRedisArgs + Send + Sync>(&self, key: T, ex: u64) -> bool {
        let result: Result<(), RedisError> = self.conn.clone().set_ex(key, b"", ex).await;
        match result {
            Ok(_) => true,
            Err(e) => {
                log::warn!("error inserting key to redis: {}", e);
                false
            }
        }
    }

    pub async fn hset_ex<
        K: ToRedisArgs + Send + Sync,
        F: ToRedisArgs + Send + Sync,
        V: ToRedisArgs + Send + Sync,
    >(
        &self,
        key: K,
        items: &[(F, V)],
        ex: u64,
    ) -> bool {
        let result: Result<(), RedisError> = redis::pipe()
            .atomic()
            .hset_multiple(&key, items)
            .expire(key, ex as i64)
            .query_async(&mut self.conn.clone())
            .await;
        match result {
            Ok(_) => true,
            Err(e) => {
                log::warn!("error hset_ex from redis: {}", e);
                false
            }
        }
    }

    pub async fn hgetall<K: ToRedisArgs + Send + Sync>(
        &self,
        key: K,
    ) -> Option<HashMap<String, String>> {
        let mut conn = self.conn.clone();
        let result: Result<HashMap<String, String>, RedisError> = conn.hgetall(&key).await;
        match result {
            Ok(output) => {
                if output.is_empty() {
                    None
                } else {
                    Some(output)
                }
            }
            Err(e) => {
                log::warn!("error hset_ex from redis: {}", e);
                None
            }
        }
    }

    /// Returns true if code is removed.
    pub async fn del<T: ToRedisArgs + Send + Sync>(&self, key: T) -> bool {
        let result: Result<(), RedisError> = self.conn.clone().del(key).await;
        match result {
            Ok(_) => true,
            Err(e) => {
                log::warn!("error removing key from redis: {}", e);
                false
            }
        }
    }

    /// Returns Some(true) if key exists, Some(false) if key does not exist, None if error.
    pub async fn contains<T: ToRedisArgs + Send + Sync>(&self, key: T) -> Option<bool> {
        let result: Result<bool, RedisError> = self.conn.clone().exists(key).await;
        match result {
            Ok(exists) => Some(exists),
            Err(e) => {
                log::warn!("error checking key in redis: {}", e);
                None
            }
        }
    }
}
