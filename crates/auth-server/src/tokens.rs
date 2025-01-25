use crate::{ACCESS_PRIVATE_KEY, CONF, REFRESH_PRIVATE_KEY};
use auth::RandBytes;
use cookie::time;
use rand::Rng;
use std::sync::LazyLock;

pub static DELETE_COOKIE_REFRESH_TOKEN: LazyLock<String> =
    LazyLock::new(|| delete_cookie_refresh_token(&CONF.cookie_domain).to_string());
static REFRESH_TOKEN_VALID_FOR: LazyLock<time::Duration> =
    LazyLock::new(|| time::Duration::seconds(CONF.refresh_token_valid_for_secs as i64));

pub(crate) fn new_access_token(sub: u32) -> Result<String, String> {
    let claims = auth::AccessToken::new(sub, CONF.access_token_valid_for_secs);
    auth::encode_claims(&claims, &ACCESS_PRIVATE_KEY).map_err(|e| e.to_string())
}

pub(crate) fn new_refresh_token<R: Rng>(
    sub: u32,
    rng: &mut R,
) -> Result<(String, auth::RefreshToken, RandBytes), String> {
    let (claims, jti_bytes) = auth::RefreshToken::new(sub, CONF.refresh_token_valid_for_secs, rng);
    let jwt = auth::encode_claims(&claims, &REFRESH_PRIVATE_KEY).map_err(|e| e.to_string())?;
    Ok((jwt, claims, jti_bytes))
}

pub fn set_cookie_refresh_token<'a>(refresh_token: &'a str, domain: &'a str) -> cookie::Cookie<'a> {
    cookie::CookieBuilder::new(auth::REFRESH_TOKEN_NAME, refresh_token)
        .expires(time::OffsetDateTime::now_utc().saturating_add(*REFRESH_TOKEN_VALID_FOR))
        .max_age(*REFRESH_TOKEN_VALID_FOR)
        .same_site(cookie::SameSite::Strict)
        .http_only(true)
        .path("/auth/")
        .domain(domain)
        .secure(true)
        .build()
}

fn delete_cookie_refresh_token(domain: &str) -> cookie::Cookie<'_> {
    cookie::CookieBuilder::new(auth::REFRESH_TOKEN_NAME, "deleted")
        .expires(time::OffsetDateTime::UNIX_EPOCH)
        .same_site(cookie::SameSite::Strict)
        .http_only(true)
        .path("/auth/")
        .domain(domain)
        .secure(true)
        .build()
}
