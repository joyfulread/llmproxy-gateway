use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use openai_apikey_manager::{OpenAiCredential, RateLimitInfo};

use crate::API_KEY_LIST;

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
        if self.expiry.is_some_and(|expiry| expiry >= now) {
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
    pub fn init() -> Self {
        let limits = Arc::new(Mutex::new(
            API_KEY_LIST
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
        let mut best_candidate = None;
        let mut highest_t_limit = 0;
        let limits = self.limits.lock().unwrap();
        // select the one with the most remaining token and a positive remaining request
        for (cred, limit) in limits.iter() {
            let t_remain = limit.tokens.get(now);
            let r_remain = limit.requests.get(now);
            if r_remain > 0 && t_remain >= highest_t_limit {
                highest_t_limit = t_remain;
                best_candidate = Some(cred);
            }
        }
        best_candidate.cloned()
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
