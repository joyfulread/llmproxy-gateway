use axum::http::HeaderValue;
use hyper::HeaderMap;
use openai_apikey_manager::OpenAiCredential;
use policy::rate_limit::RateLimitPolicy;
use regex::Regex;
use serde::Serialize;
use std::{sync::LazyLock, time::Duration};

use crate::lifecycle::rate_limiter::{Exceeded, MinuteDayRateLimit};

pub const R_LIMIT_HEADER: &str = "x-ratelimit-limit-requests";
pub const T_LIMIT_HEADER: &str = "x-ratelimit-limit-tokens";
pub const I_LIMIT_HEADER: &str = "x-ratelimit-limit-images";
pub const R_REMAIN_HEADER: &str = "x-ratelimit-remaining-requests";
pub const T_REMAIN_HEADER: &str = "x-ratelimit-remaining-tokens";
pub const I_REMAIN_HEADER: &str = "x-ratelimit-remaining-images";
pub const R_RESET_HEADER: &str = "x-ratelimit-reset-requests";
pub const T_RESET_HEADER: &str = "x-ratelimit-reset-tokens";
pub const I_RESET_HEADER: &str = "x-ratelimit-reset-images";

// Define the static LazyLock for the Regex
static DURATION_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(\d+(\.\d+)?d)?(\d+(\.\d+)?h)?(\d+(\.\d+)?m)?(\d+(\.\d+)?s)?(\d+(\.\d+)?ms)?$")
        .expect("Invalid regex")
});

pub struct RateLimitInfoWithImage {
    pub r_limit: u32,
    pub t_limit: u32,
    pub i_limit: u32,
    pub r_remain: i32,
    pub t_remain: i32,
    pub i_remain: i32,
    pub r_reset: Duration,
    pub t_reset: Duration,
    pub i_reset: Duration,
}

impl RateLimitInfoWithImage {
    pub fn from_limit_and_remain(
        policy: &RateLimitPolicy,
        rate_limit: &MinuteDayRateLimit,
    ) -> Self {
        let rate_limit_by_day = matches!(rate_limit.exceeded, Exceeded::Day);
        Self {
            r_limit: if rate_limit_by_day {
                policy.rpd
            } else {
                policy.rpm
            },
            t_limit: if rate_limit_by_day {
                policy.tpd
            } else {
                policy.tpm
            },
            i_limit: if rate_limit_by_day {
                policy.ipd
            } else {
                policy.ipm
            },
            r_remain: if rate_limit_by_day {
                rate_limit.rpm_remaining
            } else {
                rate_limit.rpd_remaining
            },
            t_remain: if rate_limit_by_day {
                rate_limit.tpm_remaining
            } else {
                rate_limit.tpd_remaining
            },
            i_remain: if rate_limit_by_day {
                rate_limit.ipm_remaining
            } else {
                rate_limit.ipd_remaining
            },
            r_reset: Duration::from_secs(rate_limit.reset_time as u64),
            t_reset: Duration::from_secs(rate_limit.reset_time as u64),
            i_reset: Duration::from_secs(rate_limit.reset_time as u64),
        }
    }

    pub fn insert_header_map(&self, headers: &mut HeaderMap) {
        headers.insert(R_LIMIT_HEADER, HeaderValue::from(self.r_limit));
        headers.insert(T_LIMIT_HEADER, HeaderValue::from(self.t_limit));
        headers.insert(I_LIMIT_HEADER, HeaderValue::from(self.i_limit));
        headers.insert(R_REMAIN_HEADER, HeaderValue::from(self.r_remain));
        headers.insert(T_REMAIN_HEADER, HeaderValue::from(self.t_remain));
        headers.insert(I_REMAIN_HEADER, HeaderValue::from(self.i_remain));
        if let Ok(reset_header) = HeaderValue::from_str(&format_duration(self.r_reset)) {
            headers.insert(R_RESET_HEADER, reset_header);
        }
        if let Ok(reset_header) = HeaderValue::from_str(&format_duration(self.t_reset)) {
            headers.insert(T_RESET_HEADER, reset_header);
        }
        if let Ok(reset_header) = HeaderValue::from_str(&format_duration(self.i_reset)) {
            headers.insert(I_RESET_HEADER, reset_header);
        }
    }
}

#[derive(Serialize)]
pub struct RateLimitInfo<'a> {
    pub model: &'a str,
    pub cred: OpenAiCredential,
    pub r_limit: u32,
    pub t_limit: u32,
    pub r_remain: u32,
    pub t_remain: u32,
    pub r_reset: Duration,
    pub t_reset: Duration,
}

impl<'a> RateLimitInfo<'a> {
    pub fn from_header_map(
        cred: OpenAiCredential,
        model: &'a str,
        headers: &HeaderMap,
    ) -> Option<RateLimitInfo<'a>> {
        Some(RateLimitInfo {
            model,
            cred,
            r_limit: headers
                .get(R_LIMIT_HEADER)
                .and_then(|v| v.to_str().ok().and_then(|v| v.parse().ok()))?,
            t_limit: headers
                .get(T_LIMIT_HEADER)
                .and_then(|v| v.to_str().ok().and_then(|v| v.parse().ok()))?,
            r_remain: headers
                .get(R_REMAIN_HEADER)
                .and_then(|v| v.to_str().ok().and_then(|v| v.parse().ok()))?,
            t_remain: headers
                .get(T_REMAIN_HEADER)
                .and_then(|v| v.to_str().ok().and_then(|v| v.parse().ok()))?,
            r_reset: headers
                .get(R_RESET_HEADER)
                .and_then(|v| v.to_str().ok().and_then(|v| parse_duration(v).ok()))?,
            t_reset: headers
                .get(T_RESET_HEADER)
                .and_then(|v| v.to_str().ok().and_then(|v| parse_duration(v).ok()))?,
        })
    }
}

fn parse_duration(duration_str: &str) -> Result<Duration, String> {
    if duration_str.is_empty() {
        return Err("Empty duration string".to_string());
    }
    let caps = DURATION_REGEX
        .captures(duration_str)
        .ok_or("Invalid duration format")?;

    let mut total_seconds = 0.0;

    if let Some(days) = caps.get(1) {
        let days = days
            .as_str()
            .trim_end_matches('d')
            .parse::<f32>()
            .map_err(|e| e.to_string())?;
        total_seconds += days * 24.0 * 60.0 * 60.0;
    }

    if let Some(hours) = caps.get(3) {
        let hours = hours
            .as_str()
            .trim_end_matches('h')
            .parse::<f32>()
            .map_err(|e| e.to_string())?;
        total_seconds += hours * 60.0 * 60.0;
    }

    if let Some(minutes) = caps.get(5) {
        let minutes = minutes
            .as_str()
            .trim_end_matches('m')
            .parse::<f32>()
            .map_err(|e| e.to_string())?;
        total_seconds += minutes * 60.0;
    }

    if let Some(seconds) = caps.get(7) {
        let seconds = seconds
            .as_str()
            .trim_end_matches('s')
            .parse::<f32>()
            .map_err(|e| e.to_string())?;
        total_seconds += seconds;
    }

    if let Some(milliseconds) = caps.get(9) {
        let milliseconds = milliseconds
            .as_str()
            .trim_end_matches("ms")
            .parse::<f32>()
            .map_err(|e| e.to_string())?;
        total_seconds += milliseconds / 1000.0;
    }

    Ok(Duration::from_secs_f32(total_seconds))
}

fn format_duration(duration: Duration) -> String {
    let total_seconds = duration.as_secs();

    let days = total_seconds / (24 * 60 * 60);
    let hours = (total_seconds % (24 * 60 * 60)) / (60 * 60);
    let minutes = (total_seconds % (60 * 60)) / 60;
    let seconds = total_seconds % 60;

    let mut formatted = String::new();

    if days > 0 {
        formatted.push_str(&format!("{}d", days));
    }
    if hours > 0 || !formatted.is_empty() {
        formatted.push_str(&format!("{}h", hours));
    }
    if minutes > 0 || !formatted.is_empty() {
        formatted.push_str(&format!("{}m", minutes));
    }
    // add seconds if greater than 0 or the string is empty
    formatted.push_str(&format!("{}s", seconds));
    formatted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_duration() {
        let test_cases = vec![
            ("1s", Duration::from_secs(1)),
            ("6m0s", Duration::from_secs(360)),
            ("1d2h3m4s", Duration::from_secs(93784)),
            ("2d", Duration::from_secs(172800)),
            ("4h", Duration::from_secs(14400)),
            ("30m", Duration::from_secs(1800)),
            ("0s", Duration::from_secs(0)),
            ("1d1h1m1s", Duration::from_secs(90061)),
            (
                "1h2.15m",
                Duration::from_secs_f32(60.0 * 60.0 + 2.15 * 60.0),
            ),
            ("2.15s", Duration::from_secs_f32(2.15)),
            ("2.15s500ms", Duration::from_secs_f32(2.65)),
        ];

        for (input, expected_secs) in test_cases {
            match parse_duration(input) {
                Ok(duration) => assert_eq!(duration, expected_secs, "Failed on input: {}", input),
                Err(e) => panic!("Failed to parse {}: {}", input, e),
            }
        }
    }

    #[test]
    fn test_parse_invalid_duration() {
        let invalid_cases = vec!["", "asdf", "10x", "1d1h1m1x"];

        for input in invalid_cases {
            if parse_duration(input).is_ok() {
                panic!("Unexpected success on invalid input: {}", input)
            }
        }
    }

    #[test]
    fn test_format_duration() {
        let test_cases = vec![
            (1, "1s"),
            (360, "6m0s"),
            (93784, "1d2h3m4s"),
            (172800, "2d0h0m0s"),
            (14400, "4h0m0s"),
            (1800, "30m0s"),
            (0, "0s"),
            (90061, "1d1h1m1s"),
        ];

        for (secs, expected_str) in test_cases {
            let duration = Duration::from_secs(secs);
            let formatted = format_duration(duration);
            assert_eq!(formatted, expected_str, "Failed on input: {:?}", duration);
        }
    }
}
