use std::collections::BTreeMap;

use axum::{
    body::Bytes,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;

use crate::{
    signature::{are_equivalent, sign_sorted_kv},
    types::Notification,
};

#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum IntOrStr<'a> {
    Int(i64),
    Str(&'a str),
}

pub fn verify_notification_signature<'a>(
    req_body_bytes: &'a Bytes,
    h5_app_secret: &str,
) -> Result<Notification<'a>, Response> {
    let Ok(notification) = serde_json::from_slice::<Notification>(req_body_bytes) else {
        log::error!("failed to parse payment notification");
        return Err(StatusCode::BAD_REQUEST.into_response());
    };
    let Ok(all_kv) = serde_json::from_slice::<BTreeMap<&str, IntOrStr>>(req_body_bytes) else {
        log::error!("failed to parse notification as key-value pairs");
        return Err(StatusCode::BAD_REQUEST.into_response());
    };
    if !verify_md5(all_kv, h5_app_secret, notification.sign) {
        log::error!("MD5 signature verification failed");
        return Err(StatusCode::BAD_REQUEST.into_response());
    }
    Ok(notification)
}

/// Compute the MD5 signature of the key-value pairs in `all_kv` and compare it with the `sign` field.
fn verify_md5(all_kv: BTreeMap<&str, IntOrStr>, key: &str, hex_sign: &str) -> bool {
    let sig_bytes = sign_sorted_kv(all_kv.into_iter().filter(|(k, _)| *k != "sign"), key);
    matches!(are_equivalent(hex_sign, sig_bytes.as_slice()), Ok(true))
}
