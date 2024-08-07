#![allow(dead_code)]
use std::{
    net::{Ipv4Addr, SocketAddr, SocketAddrV4},
    sync::LazyLock,
};

use isahc::config::ResolveMap;

pub const GATEWAY_ADDR: SocketAddr =
    SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(127, 0, 0, 1), 8080));
pub const CERT_BUNDLE: &str = "../../certs/ca.crt";
pub static JWT: LazyLock<String> = LazyLock::new(|| gen_jwt());
pub static REFRESH_TOKEN: LazyLock<String> = LazyLock::new(|| gen_refresh_token());
pub static DNS_RESOLVE: LazyLock<ResolveMap> = LazyLock::new(|| {
    ResolveMap::new()
        .add("example.com", 8080, Ipv4Addr::new(127, 0, 0, 1))
        .add("www.example.com", 8080, Ipv4Addr::new(127, 0, 0, 1))
        .add("example.com", 8443, Ipv4Addr::new(127, 0, 0, 1))
        .add("www.example.com", 8443, Ipv4Addr::new(127, 0, 0, 1))
});

const USER_ID: u64 = 666;
const ENCODING_KEY: &str = "../../keys/eddsa_mock_private.pem";
const ENCODING_KEY_REFRESH: &str = "../../keys/eddsa_mock-refresh_private.pem";

fn gen_jwt() -> String {
    let encoding_key = auth::load_encoding_key(ENCODING_KEY).unwrap();
    let jwt = auth::encode_claims(
        &auth::Claims {
            sub: USER_ID,
            exp: jsonwebtoken::get_current_timestamp() + 60 * 60,
            ext: auth::NoExtension {},
        },
        &encoding_key,
    )
    .unwrap();
    format!("bearer {}", jwt)
}

pub fn gen_jwt_no_bearer() -> String {
    let encoding_key = auth::load_encoding_key(ENCODING_KEY).unwrap();
    auth::encode_claims(
        &auth::Claims {
            sub: USER_ID,
            exp: jsonwebtoken::get_current_timestamp() + 60 * 60,
            ext: auth::NoExtension {},
        },
        &encoding_key,
    )
    .unwrap()
}

fn gen_refresh_token() -> String {
    let encoding_key = auth::load_encoding_key(ENCODING_KEY_REFRESH).unwrap();
    auth::encode_claims(
        &auth::RefreshToken {
            sub: USER_ID,
            exp: jsonwebtoken::get_current_timestamp() + 60 * 60,
            ext: auth::RefreshExt {
                jti: "refresh-token-id".into(),
            },
        },
        &encoding_key,
    )
    .unwrap()
}

pub fn expired_jwt() -> String {
    let encoding_key = auth::load_encoding_key(ENCODING_KEY).unwrap();
    let jwt = auth::encode_claims(
        &auth::Claims {
            sub: USER_ID,
            exp: jsonwebtoken::get_current_timestamp() - 30,
            ext: auth::NoExtension {},
        },
        &encoding_key,
    )
    .unwrap();
    format!("Bearer {}", jwt)
}

#[derive(serde::Serialize)]
struct NoExpClaim {
    sub: u64,
}

pub fn mal_formed_jwt() -> String {
    let encoding_key = auth::load_encoding_key(ENCODING_KEY).unwrap();
    format!(
        "Bearer {}",
        auth::encode_claims(&NoExpClaim { sub: USER_ID }, &encoding_key).unwrap()
    )
}
