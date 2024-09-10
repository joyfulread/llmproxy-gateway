use std::io::Read as _;

use crate::{AppState, CAPTCHA_SECRET, CONF};
use axum::body::Body;
use http_body_util::BodyExt as _;
use hyper::body::Buf as _;
use serde::{Deserialize, Serialize};

pub const CAPTCHA_MAX_LEN: usize = 2048;

#[derive(Serialize)]
struct Verify<'a> {
    secret: &'a str,
    response: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    remoteip: Option<&'a str>,
}

#[derive(Deserialize)]
struct VerifySuccess {
    success: bool,
}

#[derive(Deserialize)]
struct VerifyContent<'a> {
    hostname: &'a str,
    action: &'a str,
    // cdata: "sessionid-123456789"
}

impl AppState {
    pub async fn verify_captcha_token(
        &self,
        captcha_token: &str,
        expected_action: &str,
        expected_host_names: &[String],
        remoteip: Option<&str>,
    ) -> bool {
        let req = self
            .outgoing_client
            .post(CONF.captcha_endpoint.clone())
            .json(&Verify {
                secret: &CAPTCHA_SECRET,
                response: captcha_token,
                remoteip,
            })
            .send()
            .await;
        let req = match req {
            Ok(req) => req,
            Err(e) => {
                log::error!("Error making request to captcha: {e}");
                return false;
            }
        };
        if !req.status().is_success() {
            return false;
        }
        let bytes = match req.bytes().await {
            Ok(bytes) => bytes,
            Err(e) => {
                log::error!("Error receiving data from captcha service: {e}");
                return false;
            }
        };
        let rsp_success: VerifySuccess = match serde_json::from_slice(&bytes) {
            Ok(rsp) => rsp,
            Err(e) => {
                log::error!("Error decoding success field from captcha service: {e}");
                return false;
            }
        };
        if !rsp_success.success {
            return false;
        }
        let rsp: VerifyContent = match serde_json::from_slice(&bytes) {
            Ok(rsp) => rsp,
            Err(e) => {
                log::error!("Error decoding data from captcha service: {e}");
                return false;
            }
        };
        rsp.action == expected_action && expected_host_names.iter().any(|n| n == rsp.hostname)
    }
}

pub async fn read_token_from_body(body: Body) -> Option<String> {
    let Ok(captcha_token_bytes) = body.collect().await else {
        log::warn!("failed to receive all captcha_token_bytes");
        return None;
    };
    let mut captcha_token_reader = captcha_token_bytes.aggregate().reader();
    let mut captcha_token = String::with_capacity(CAPTCHA_MAX_LEN); // preallocate to max length
    if captcha_token_reader
        .read_to_string(&mut captcha_token)
        .is_err()
    {
        log::warn!("failed to read captcha_token into string");
        return None;
    }
    Some(captcha_token)
}
