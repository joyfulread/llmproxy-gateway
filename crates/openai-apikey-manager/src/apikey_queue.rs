use std::{
    cmp::Ordering,
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use openai_apikey_manager::{OpenAiCredential, RateLimitInfo};
use rand::{thread_rng, Rng};

/// A structure to hold a value that has an expiry time.
pub struct ExpiringValue {
    value: u32,
    default_value: u32,
    expiry: Option<Instant>,
}

impl ExpiringValue {
    /// Retrieves the value if it hasn't expired, otherwise returns the default value.
    #[inline]
    pub fn get(&self, now: Instant) -> u32 {
        // what is not expired:
        // - when expiry is None, it is always valid,
        // - when expiry is set, if expiry >= now, it is valid.
        if self.expiry.is_some_and(|expiry| expiry < now) {
            self.default_value
        } else {
            self.value
        }
    }
}

#[derive(Default)]
pub struct Limits {
    tokens: ExpiringValue,
    requests: ExpiringValue,
}

#[derive(Clone)]
pub struct ApiKeyQueue {
    limits: Arc<Mutex<HashMap<OpenAiCredential, Limits>>>,
}

impl ApiKeyQueue {
    pub fn init(api_keys: &[OpenAiCredential]) -> Self {
        let limits = Arc::new(Mutex::new(
            api_keys
                .iter()
                .map(|key| (key.clone(), Default::default()))
                .collect(),
        ));
        Self { limits }
    }

    pub fn on_ratelimit_update(&self, rate_limit_info: RateLimitInfo) -> Result<(), String> {
        log::info!("rate_limit_info: {rate_limit_info}");
        self.update_limits(rate_limit_info)?;
        Ok(())
    }

    /// All credit would have been exhausted if the return value is None.
    /// When get_api_key, we do not consider expiry on these limits.
    pub fn get_api_key(&self) -> Option<OpenAiCredential> {
        let now = Instant::now();
        let mut best_candidates = Vec::new();
        let mut highest_t_limit = 0;
        let limits = self.limits.lock().unwrap();
        // select the one with the most remaining token and a positive remaining request
        for (cred, limit) in limits.iter() {
            let t_remain = limit.tokens.get(now);
            let r_remain = limit.requests.get(now);
            if r_remain > 0 && t_remain > 0 {
                match t_remain.cmp(&highest_t_limit) {
                    Ordering::Less => {}
                    Ordering::Equal => {
                        best_candidates.push(cred);
                    }
                    Ordering::Greater => {
                        highest_t_limit = t_remain;
                        best_candidates.clear();
                        best_candidates.push(cred);
                    }
                }
            }
        }
        if best_candidates.is_empty() {
            None
        } else {
            let select = thread_rng().gen_range(0..best_candidates.len());
            Some(best_candidates[select].clone())
        }
    }

    fn update_limits(&self, rate_limit_info: RateLimitInfo) -> Result<(), String> {
        match self.limits.lock().unwrap().get_mut(&rate_limit_info.cred) {
            Some(remaining_req) => {
                remaining_req.requests.default_value = rate_limit_info.r_limit;
                remaining_req.requests.value = rate_limit_info.r_remain;
                remaining_req.requests.expiry = Some(expiry(rate_limit_info.r_reset));
                remaining_req.tokens.default_value = rate_limit_info.t_limit;
                remaining_req.tokens.value = rate_limit_info.t_remain;
                remaining_req.tokens.expiry = Some(expiry(rate_limit_info.t_reset));
                Ok(())
            }
            None => Err(format!("api_key_not_found: {}", rate_limit_info.cred)),
        }
    }
}

#[inline]
fn expiry(ttl: Duration) -> Instant {
    Instant::now() + ttl
}

impl Default for ExpiringValue {
    fn default() -> Self {
        Self {
            value: u32::MAX,
            default_value: u32::MAX,
            expiry: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn test_get_api_key_selection_logic() {
        // Create dummy API keys
        let api_key1 = OpenAiCredential {
            api_key: "dummy_key_1".to_string(),
            org_id: None,
            project_id: None,
        };

        let api_key2 = OpenAiCredential {
            api_key: "dummy_key_2".to_string(),
            org_id: None,
            project_id: None,
        };

        let api_keys = vec![api_key1.clone(), api_key2.clone()];

        let queue = ApiKeyQueue::init(&api_keys);

        // Set rate limits for both keys
        let rate_limit_info1 = RateLimitInfo {
            cred: api_key1.clone(),
            r_limit: 5000,
            t_limit: 10000,
            r_remain: 4000,
            t_remain: 9000,
            r_reset: Duration::from_secs(60),
            t_reset: Duration::from_secs(120),
        };

        let rate_limit_info2 = RateLimitInfo {
            cred: api_key2.clone(),
            r_limit: 5000,
            t_limit: 50000,
            r_remain: 3000,
            t_remain: 80000,
            r_reset: Duration::from_secs(60),
            t_reset: Duration::from_secs(120),
        };

        queue.on_ratelimit_update(rate_limit_info1).unwrap();
        queue.on_ratelimit_update(rate_limit_info2).unwrap();

        // Ensure that the key with the most remaining tokens is chosen
        let selected_key = queue.get_api_key().unwrap();
        assert_eq!(selected_key, api_key2);

        // Exhaust remaining requests for the key with higher remaining tokens
        let rate_limit_info2_exhausted = RateLimitInfo {
            cred: api_key2.clone(),
            r_limit: 5000,
            t_limit: 50000,
            r_remain: 0,
            t_remain: 80000,
            r_reset: Duration::from_secs(60),
            t_reset: Duration::from_secs(120),
        };
        queue
            .on_ratelimit_update(rate_limit_info2_exhausted)
            .unwrap();

        // Ensure that the first key is chosen as the second key has no remaining requests
        let selected_key = queue.get_api_key().unwrap();
        assert_eq!(selected_key, api_key1);
    }

    #[test]
    fn test_expiry_logic() {
        // Create dummy API keys
        let api_key1 = OpenAiCredential {
            api_key: "dummy_key_1".to_string(),
            org_id: None,
            project_id: None,
        };

        let api_key2 = OpenAiCredential {
            api_key: "dummy_key_2".to_string(),
            org_id: None,
            project_id: None,
        };

        let api_keys = vec![api_key1.clone(), api_key2.clone()];

        let queue = ApiKeyQueue::init(&api_keys);

        // Set initial rate limits
        let rate_limit_info1 = RateLimitInfo {
            cred: api_key1.clone(),
            r_limit: 5000,
            t_limit: 300,
            r_remain: 4000,
            t_remain: 50,
            r_reset: Duration::from_secs(60),
            t_reset: Duration::from_secs(1), // Quick expiry for testing
        };

        let rate_limit_info2 = RateLimitInfo {
            cred: api_key2.clone(),
            r_limit: 5000,
            t_limit: 200,
            r_remain: 3000,
            t_remain: 150,
            r_reset: Duration::from_secs(60),
            t_reset: Duration::from_secs(60),
        };

        queue.on_ratelimit_update(rate_limit_info1).unwrap();
        queue.on_ratelimit_update(rate_limit_info2).unwrap();

        // Ensure that the key with the most remaining tokens is chosen initially
        let selected_key = queue.get_api_key().unwrap();
        assert_eq!(selected_key, api_key2);

        // Wait for the first key's tokens to expire
        std::thread::sleep(Duration::from_secs(2));

        // Ensure that the key with the default token limit (as the remaining tokens have expired) is chosen
        let selected_key = queue.get_api_key().unwrap();
        assert_eq!(selected_key, api_key1);
    }

    #[test]
    fn test_get_api_key_with_remaining_request_constraint() {
        // Create dummy API keys
        let api_key1 = OpenAiCredential {
            api_key: "dummy_key_1".to_string(),
            org_id: None,
            project_id: None,
        };

        let api_key2 = OpenAiCredential {
            api_key: "dummy_key_2".to_string(),
            org_id: None,
            project_id: None,
        };

        let api_keys = vec![api_key1.clone(), api_key2.clone()];

        let queue = ApiKeyQueue::init(&api_keys);

        // Set rate limits for both keys
        let rate_limit_info1 = RateLimitInfo {
            cred: api_key1.clone(),
            r_limit: 5000,
            t_limit: 10000,
            r_remain: 0, // Set remaining requests to 0
            t_remain: 9000,
            r_reset: Duration::from_secs(60),
            t_reset: Duration::from_secs(120),
        };

        let rate_limit_info2 = RateLimitInfo {
            cred: api_key2.clone(),
            r_limit: 5000,
            t_limit: 50000,
            r_remain: 3000,
            t_remain: 80000,
            r_reset: Duration::from_secs(60),
            t_reset: Duration::from_secs(120),
        };

        queue.on_ratelimit_update(rate_limit_info1).unwrap();
        queue.on_ratelimit_update(rate_limit_info2).unwrap();

        // Ensure that the key with positive remaining requests and most tokens is chosen
        let selected_key = queue.get_api_key().unwrap();
        assert_eq!(selected_key, api_key2);

        // Exhaust remaining requests for the second key
        let rate_limit_info2_exhausted = RateLimitInfo {
            cred: api_key2.clone(),
            r_limit: 5000,
            t_limit: 50000,
            r_remain: 0,
            t_remain: 80000,
            r_reset: Duration::from_secs(60),
            t_reset: Duration::from_secs(120),
        };
        queue
            .on_ratelimit_update(rate_limit_info2_exhausted)
            .unwrap();

        // Ensure that no key is selected as both keys have no remaining requests
        let selected_key = queue.get_api_key();
        assert!(selected_key.is_none());
    }
}
