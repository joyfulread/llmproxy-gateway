use hyper::Uri;
use redis::{aio::MultiplexedConnection, AsyncCommands, RedisError, ToRedisArgs};
use std::time::Duration;

const REDIS_CONNECTION_TIMEOUT: Duration = Duration::from_secs(2);
const REDIS_RESPONSE_TIMEOUT: Duration = Duration::from_secs(1);

pub struct KeyStore {
    conn: MultiplexedConnection,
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
    pub async fn insert_ex<T: ToRedisArgs + Send + Sync>(&self, key: T, ex: u64) -> bool {
        let result: Result<(), RedisError> = self.conn.clone().set_ex(key, b"", ex).await;
        match result {
            Ok(_) => true,
            Err(e) => {
                log::warn!("error inserting jti to redis: {}", e);
                false
            }
        }
    }

    /// Returns true if code is removed.
    pub async fn remove<T: ToRedisArgs + Send + Sync>(&self, key: T) -> bool {
        let result: Result<(), RedisError> = self.conn.clone().del(key).await;
        match result {
            Ok(_) => true,
            Err(e) => {
                log::warn!("error removing key from redis: {}", e);
                false
            }
        }
    }

    /// Returns Some(true) if key exists, Some(false) if key exists, None if error.
    pub async fn contains<T: ToRedisArgs + Send + Sync>(&self, key: T) -> Option<bool> {
        let result: Result<bool, RedisError> = self.conn.clone().exists(key).await;
        match result {
            Ok(exists) => Some(exists),
            Err(e) => {
                log::warn!("error checking jti in redis: {}", e);
                None
            }
        }
    }
}
