#![allow(dead_code)]
use reqwest::Client;
use std::{
    net::{Ipv4Addr, SocketAddr, SocketAddrV4},
    sync::LazyLock,
};

const GATEWAY_ADDR: SocketAddr =
    SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(127, 0, 0, 1), 8080));
const CA_CERT: &str = "../../certs/ca.crt";
pub static CLIENT: LazyLock<Client> = LazyLock::new(|| client());
pub static JWT: LazyLock<String> = LazyLock::new(|| gen_jwt());

fn client() -> reqwest::Client {
    let cert_bytes = std::fs::read(CA_CERT).unwrap();
    let cert = reqwest::Certificate::from_pem(&cert_bytes).unwrap();
    reqwest::ClientBuilder::new()
        .resolve("example.com", GATEWAY_ADDR)
        .resolve("www.example.com", GATEWAY_ADDR)
        .tls_built_in_root_certs(false)
        .add_root_certificate(cert)
        .no_proxy()
        .build()
        .unwrap()
}

const USERT_ID: u64 = 666;
const ENCODING_KEY: &str = "../../keys/eddsa_mock_private.pem";

fn gen_jwt() -> String {
    let encoding_key = auth::load_encoding_key(ENCODING_KEY).unwrap();
    auth::encode_claims(
        &auth::Claims {
            sub: USERT_ID,
            exp: jsonwebtoken::get_current_timestamp() + 60 * 60,
            ext: auth::NoExtension {},
        },
        &encoding_key,
    )
    .unwrap()
}

pub fn expired_jwt() -> String {
    let encoding_key = auth::load_encoding_key(ENCODING_KEY).unwrap();
    auth::encode_claims(
        &auth::Claims {
            sub: USERT_ID,
            exp: jsonwebtoken::get_current_timestamp() - 30,
            ext: auth::NoExtension {},
        },
        &encoding_key,
    )
    .unwrap()
}

#[derive(serde::Serialize)]
struct NoExpClaim {
    sub: u64,
}

pub fn mal_formed_jwt() -> String {
    let encoding_key = auth::load_encoding_key(ENCODING_KEY).unwrap();
    auth::encode_claims(&NoExpClaim { sub: USERT_ID }, &encoding_key).unwrap()
}
