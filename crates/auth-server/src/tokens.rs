use crate::CONF;
use cookie::time;
use jsonwebtoken::{get_current_timestamp, EncodingKey};
use std::sync::LazyLock;

pub static TOKEN_COOKIE_DOMAIN: LazyLock<String> =
    LazyLock::new(|| CONF.auth_server_domain.domain().unwrap().to_string());
pub static DELETE_COOKIE_REFRESH_TOKEN: LazyLock<String> =
    LazyLock::new(|| delete_cookie_refresh_token(&TOKEN_COOKIE_DOMAIN).to_string());
static REFRESH_TOKEN_VALID_FOR: LazyLock<time::Duration> =
    LazyLock::new(|| time::Duration::seconds(CONF.refresh_token_valid_for_secs as i64));

pub fn new_access_token(access_private_key: &EncodingKey, sub: u64) -> Result<String, String> {
    let claims = auth::AccessToken {
        sub,
        exp: get_current_timestamp() + CONF.access_token_valid_for_secs,
        ext: auth::AccessExtension {},
    };
    auth::encode_claims(&claims, access_private_key).map_err(|e| e.to_string())
}

pub fn new_refresh_token(
    refresh_private_key: &EncodingKey,
    jti: String,
    sub: u64,
) -> Result<String, String> {
    let claims = auth::RefreshToken {
        sub,
        exp: get_current_timestamp() + CONF.refresh_token_valid_for_secs,
        ext: auth::RefreshExtension { jti },
    };
    auth::encode_claims(&claims, refresh_private_key).map_err(|e| e.to_string())
}

pub fn set_cookie_refresh_token<'a>(refresh_token: &'a str, domain: &'a str) -> cookie::Cookie<'a> {
    cookie::CookieBuilder::new(auth::REFRESH_TOKEN_NAME, refresh_token)
        .expires(time::OffsetDateTime::now_utc().saturating_add(*REFRESH_TOKEN_VALID_FOR))
        .same_site(cookie::SameSite::Strict)
        .http_only(true)
        .path("/refresh")
        .domain(domain)
        .secure(true)
        .build()
}

fn delete_cookie_refresh_token(domain: &str) -> cookie::Cookie<'_> {
    cookie::CookieBuilder::new(auth::REFRESH_TOKEN_NAME, "deleted")
        .expires(time::OffsetDateTime::UNIX_EPOCH)
        .same_site(cookie::SameSite::Strict)
        .http_only(true)
        .path("/refresh")
        .domain(domain)
        .secure(true)
        .build()
}
