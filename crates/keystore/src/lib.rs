use redis::{aio::MultiplexedConnection, AsyncCommands, RedisError, Script, ToRedisArgs};
use std::{collections::HashMap, sync::LazyLock, time::Duration};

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
    pub async fn new(redis_url: &str) -> Result<Self, String> {
        let redis =
            redis::Client::open(redis_url).map_err(|e| format!("invalid redis url {}", e))?;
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

    pub async fn zadd_ex_limit_rm_min<
        K: ToRedisArgs + Send + Sync,
        M: ToRedisArgs + Send + Sync,
        S: ToRedisArgs + Send + Sync,
        E: ToRedisArgs + Send + Sync,
        L: ToRedisArgs + Send + Sync,
    >(
        &self,
        key: K,
        score: S,
        member: M,
        ex: E,
        limit: L,
    ) -> bool {
        const SCRIPT: &str = r#"
        local key = KEYS[1]
        local score = tonumber(ARGV[1])
        local member = ARGV[2]
        local ex = tonumber(ARGV[3])
        local card_limit = tonumber(ARGV[4])

        -- Add new member
        redis.call('ZADD', key, score, member)

        -- Restrict key cardinality
        local current_card = redis.call('ZCARD', key)
        if current_card > card_limit then
            local num_to_remove = current_card - card_limit
            redis.call('ZREMRANGEBYRANK', key, 0, num_to_remove - 1)
        end

        -- Refresh expiry to the latest
        redis.call('EXPIRE', key, ex)
        "#;
        static REDIS_SCRIPT: LazyLock<Script> = LazyLock::new(|| Script::new(SCRIPT));

        let mut conn = self.conn.clone();
        let result: Result<(), _> = REDIS_SCRIPT
            .key(key)
            .arg(score)
            .arg(member)
            .arg(ex)
            .arg(limit)
            .invoke_async(&mut conn)
            .await;

        match result {
            Ok(_) => true,
            Err(e) => {
                log::warn!("error zadd_ex_limit_rm_min from redis: {}", e);
                false
            }
        }
    }

    pub async fn zscore<K: ToRedisArgs + Send + Sync, M: ToRedisArgs + Send + Sync>(
        &self,
        key: K,
        member: M,
    ) -> Option<u64> {
        let mut conn = self.conn.clone();
        let result: Result<u64, _> = conn.zscore(key, member).await;
        match result {
            Ok(score) => Some(score),
            Err(e) => {
                log::warn!("error zscore from redis: {}", e);
                None
            }
        }
    }

    pub async fn zrem<K: ToRedisArgs + Send + Sync, M: ToRedisArgs + Send + Sync>(
        &self,
        key: K,
        member: M,
    ) -> bool {
        let mut conn = self.conn.clone();
        let result: Result<(), _> = conn.zrem(key, member).await;
        match result {
            Ok(_) => true,
            Err(e) => {
                log::warn!("error zrem from redis: {}", e);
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
}
