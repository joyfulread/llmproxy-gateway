use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use keyed_priority_queue::KeyedPriorityQueue;
use openai_apikey_manager::{OpenAiCredential, RateLimitInfo};

use crate::API_KEY_LIST;

const LEEWAY: Duration = Duration::from_secs(2);
const RESET_PERIOD: Duration = Duration::from_secs(1);

#[derive(Clone)]
pub struct ApiKeyQueue {
    remaining_tokens: Arc<Mutex<KeyedPriorityQueue<OpenAiCredential, (u32, Instant)>>>,
    remaining_requests: Arc<Mutex<HashMap<OpenAiCredential, (u32, Instant)>>>,
}

// TODO:
// 1. improve this sub-system later to allow for dynamic update of API keys
//    without restarting the server.
// 2. email monitoring API usages to admins.
impl ApiKeyQueue {
    pub fn init() -> Self {
        let one_day_later = one_day_later();
        let remaining_requests = API_KEY_LIST
            .iter()
            .map(|key| (key.clone(), (u32::MAX, one_day_later)))
            .collect();
        let mut remaining_tokens = KeyedPriorityQueue::new();
        for key in API_KEY_LIST.iter() {
            remaining_tokens.push(key.clone(), (u32::MAX, one_day_later));
        }
        let queue = Self {
            remaining_tokens: Arc::new(Mutex::new(remaining_tokens)),
            remaining_requests: Arc::new(Mutex::new(remaining_requests)),
        };
        spawn_periodic_reset(queue.clone());
        queue
    }

    pub fn on_ratelimit_update(&self, rate_limit_info: RateLimitInfo) -> Result<(), String> {
        log::info!("rate_limit_info: {rate_limit_info}");
        self.update_remaining_requests(
            &rate_limit_info.cred,
            rate_limit_info.r_remain,
            rate_limit_info.r_reset,
        )?;
        self.update_remaining_tokens(
            &rate_limit_info.cred,
            rate_limit_info.t_remain,
            rate_limit_info.t_reset,
        )?;
        Ok(())
    }

    /// All credit would have been exhausted if the return value is None.
    /// When get_api_key, we do not consider expiry on these limits.
    pub fn get_api_key(&self) -> Option<OpenAiCredential> {
        let remaining_tokens = self.remaining_tokens.lock().unwrap();
        let remaining_requests = self.remaining_requests.lock().unwrap();
        for (cred, (t_remain, _)) in remaining_tokens.iter() {
            if remaining_requests.get(cred).is_some_and(|(r, _)| *r > 0) && *t_remain > 0 {
                log::info!("get_api_key: {cred}");
                return Some(cred.clone());
            }
        }
        None
    }

    /// Reset remainings after expiry + LEEWAY
    fn scan_reset(&self) {
        let now = Instant::now();
        self.scan_reset_tokens(now);
        self.scan_reset_requests(now);
    }

    fn scan_reset_tokens(&self, now: Instant) {
        let mut remaining_tokens = self.remaining_tokens.lock().unwrap();
        let one_day_later = now + Duration::from_secs(24 * 60 * 60);
        let pre_scan = remaining_tokens
            .iter()
            .filter_map(|(key, (_, reset))| {
                if *reset + LEEWAY < now {
                    Some(key.clone())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        for key in pre_scan {
            if remaining_tokens
                .set_priority(&key, (u32::MAX, one_day_later))
                .is_err()
            {
                panic!("api_key_not_found: {key}");
            }
            log::info!("reset_token_for_api_key: {key}");
        }
    }

    fn scan_reset_requests(&self, now: Instant) {
        let one_day_later = now + Duration::from_secs(24 * 60 * 60);
        self.remaining_requests
            .lock()
            .unwrap()
            .iter_mut()
            .for_each(|(key, (remain, reset))| {
                if *reset + LEEWAY < now {
                    *remain = u32::MAX;
                    *reset = one_day_later;
                    log::info!("reset_request_for_api_key: {key}");
                }
            });
    }

    fn update_remaining_requests(
        &self,
        cred: &OpenAiCredential,
        r_remain: u32,
        r_reset: u64,
    ) -> Result<(), String> {
        match self.remaining_requests.lock().unwrap().get_mut(cred) {
            Some(remaining_req) => {
                *remaining_req = (r_remain, seconds_later(r_reset));
                Ok(())
            }
            None => Err(format!("api_key_not_found: {cred}")),
        }
    }

    fn update_remaining_tokens(
        &self,
        cred: &OpenAiCredential,
        t_remain: u32,
        t_reset: u64,
    ) -> Result<(), String> {
        self.remaining_tokens
            .lock()
            .unwrap()
            .set_priority(cred, (t_remain, seconds_later(t_reset)))
            .map_err(|_| format!("api_key_not_found: {cred}"))
            .map(|_| ())
    }
}

fn spawn_periodic_reset(api_key_queue: ApiKeyQueue) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(RESET_PERIOD).await;
            api_key_queue.scan_reset();
        }
    });
}

#[inline]
fn seconds_later(secs: u64) -> Instant {
    Instant::now() + Duration::from_secs(secs)
}

#[inline]
fn one_day_later() -> Instant {
    Instant::now() + Duration::from_secs(24 * 60 * 60)
}
