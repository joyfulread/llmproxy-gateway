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
    let notification = decode_notification(req_body_bytes)?;
    let all_kv = decode_as_treemap(req_body_bytes)?;
    verify_md5(all_kv, h5_app_secret, notification.sign)?;
    Ok(notification)
}

fn decode_notification(req_body_bytes: &Bytes) -> Result<Notification, Response> {
    let Ok(notification) = serde_json::from_slice::<Notification>(req_body_bytes) else {
        log::error!("failed to parse payment notification");
        return Err(StatusCode::BAD_REQUEST.into_response());
    };
    Ok(notification)
}

fn decode_as_treemap(req_body_bytes: &Bytes) -> Result<BTreeMap<&str, IntOrStr>, Response> {
    let Ok(all_kv) = serde_json::from_slice::<BTreeMap<&str, IntOrStr>>(req_body_bytes) else {
        log::error!("failed to parse notification as key-value pairs");
        return Err(StatusCode::BAD_REQUEST.into_response());
    };
    Ok(all_kv)
}

/// Compute the MD5 signature of the key-value pairs in `all_kv` and compare it with the `sign` field.
fn verify_md5(all_kv: BTreeMap<&str, IntOrStr>, key: &str, hex_sign: &str) -> Result<(), Response> {
    let sig_bytes = sign_sorted_kv(all_kv.into_iter().filter(|(k, _)| *k != "sign"), key);
    if !matches!(are_equivalent(hex_sign, sig_bytes.as_slice()), Ok(true)) {
        log::error!("MD5 signature verification failed");
        Err(StatusCode::BAD_REQUEST.into_response())
    } else {
        Ok(())
    }
}
