mod common;
use common::*;
use cookie::time;
use http::{
    header::{AUTHORIZATION, COOKIE},
    Method, StatusCode,
};
use reqwest::Client;
use std::{sync::LazyLock, time::Duration};

const URL: &str = "https://example.com:8443";
const URL_API: &str = "https://example.com:8443/api";
const URL_REFRESH: &str = "https://example.com:8443/refresh";
const URL_QUERY_TEST: &str = "https://example.com:8443/query_test";
const URL_ALT_QUERY_STRING_TEST: &str = "https://example.com:8443/query/";
const URL_ALT: &str = "https://www.example.com:8443";
const URL_API_ALT: &str = "https://www.example.com:8443/api";
const ROOT_IP_RATE_LIMIT: usize = 20;
const API_IP_RATE_LIMIT: usize = 30;
const API_ID_RATE_LIMIT: usize = 20;

pub static CLIENT: LazyLock<Client> = LazyLock::new(client);

fn client() -> reqwest::Client {
    let cert_bytes = std::fs::read(CA_CERT).unwrap();
    let cert = reqwest::Certificate::from_pem(&cert_bytes).unwrap();
    reqwest::ClientBuilder::new()
        .resolve("example.com", GATEWAY_ADDR)
        .resolve("www.example.com", GATEWAY_ADDR)
        .use_rustls_tls()
        .http1_only()
        .tls_built_in_root_certs(false)
        .add_root_certificate(cert)
        .no_proxy()
        .build()
        .unwrap()
}

async fn request_root(method: Method, expect: &str) {
    let response = CLIENT
        .request(method, format!("{}/hello_world", URL))
        .send()
        .await
        .unwrap();
    assert!(response.status().is_success());
    assert_eq!(response.text().await.unwrap(), expect)
}

async fn request_api(method: Method, expect: &str) {
    let response = CLIENT
        .request(method, URL_API)
        .header(AUTHORIZATION, JWT.as_str())
        .send()
        .await
        .unwrap();
    assert!(response.status().is_success());
    let auth = response
        .headers()
        .get(AUTHORIZATION)
        .unwrap()
        .to_str()
        .unwrap();
    let access_token = auth::decode_payload::<auth::AccessToken>(auth).unwrap();
    assert_eq!(access_token.sub, 666);
    assert_eq!(response.text().await.unwrap(), expect);
}

async fn request_api_no_auth(method: Method) {
    let response = CLIENT.request(method, URL_API).send().await.unwrap();
    assert!(response.status().is_client_error());
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

async fn request_api_invalid_auth(method: Method) {
    let response = CLIENT
        .request(method, URL_API)
        .header(AUTHORIZATION, "bad-token")
        .send()
        .await
        .unwrap();
    assert!(response.status().is_client_error());
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

async fn request_assert_code(method: Method, url: &str, code: StatusCode) {
    let response = CLIENT.request(method, url).send().await.unwrap();
    assert_eq!(response.status(), code);
}

async fn request_assert_code_auth(method: Method, url: &str, code: StatusCode) {
    let response = CLIENT
        .request(method, url)
        .header(AUTHORIZATION, JWT.as_str())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), code);
}

#[tokio::test]
async fn test_00_basic_connectivity() {
    request_root(Method::GET, "0").await
}

/// weight 2, 1
#[tokio::test]
async fn test_01_load_balancing() {
    request_root(Method::GET, "0").await;
    request_root(Method::POST, "1").await;

    request_root(Method::GET, "1").await;

    request_root(Method::GET, "2").await;
    request_root(Method::POST, "3").await;

    request_root(Method::GET, "2").await;

    request_root(Method::POST, "4").await;
    request_root(Method::GET, "5").await;

    request_root(Method::GET, "3").await;

    request_root(Method::POST, "6").await;
    request_root(Method::POST, "7").await;
}

#[tokio::test]
async fn test_02_api_authentication() {
    request_api(Method::GET, "0").await;
    request_api(Method::PUT, "1").await;
    request_api(Method::POST, "2").await;
}

#[tokio::test]
async fn test_03_api_invalid_authentication() {
    request_api_no_auth(Method::GET).await;
    request_api_invalid_auth(Method::GET).await;
}

#[tokio::test]
async fn test_04_api_method_not_allowed() {
    request_assert_code(
        Method::DELETE,
        &format!("{}/hello_world", URL),
        StatusCode::METHOD_NOT_ALLOWED,
    )
    .await;
    request_assert_code(
        Method::PUT,
        &format!("{}/hello_world", URL),
        StatusCode::METHOD_NOT_ALLOWED,
    )
    .await;
    request_assert_code(
        Method::TRACE,
        &format!("{}/hello_world", URL),
        StatusCode::METHOD_NOT_ALLOWED,
    )
    .await;
}

#[tokio::test]
async fn test_05_not_found() {
    request_assert_code(
        Method::GET,
        &format!("{}/not_found", URL),
        StatusCode::NOT_FOUND,
    )
    .await;
}

#[tokio::test]
async fn test_06_alt_paths() {
    request_assert_code(
        Method::GET,
        &format!("{}/hello_world/", URL),
        StatusCode::OK,
    )
    .await;
    request_assert_code_auth(Method::GET, &format!("{}/", URL_API), StatusCode::OK).await;
}

#[tokio::test]
async fn test_07_ip_rate_limiting() {
    tokio::time::sleep(Duration::from_secs(2)).await;
    for _ in 0..ROOT_IP_RATE_LIMIT {
        request_assert_code(Method::GET, &format!("{}/hello_world", URL), StatusCode::OK).await;
    }
    for _ in 0..5 {
        request_assert_code(
            Method::GET,
            &format!("{}/hello_world", URL),
            StatusCode::TOO_MANY_REQUESTS,
        )
        .await;
    }
}

#[tokio::test]
async fn test_08_api_ip_rate_limiting() {
    tokio::time::sleep(Duration::from_secs(2)).await;
    for _ in 0..API_IP_RATE_LIMIT {
        request_assert_code(Method::GET, URL_API, StatusCode::UNAUTHORIZED).await;
    }
    for _ in 0..5 {
        request_assert_code(Method::GET, URL_API, StatusCode::TOO_MANY_REQUESTS).await;
    }
}

#[tokio::test]
async fn test_09_api_id_rate_limiting() {
    tokio::time::sleep(Duration::from_secs(2)).await;
    for _ in 0..API_ID_RATE_LIMIT {
        request_assert_code_auth(Method::GET, URL_API, StatusCode::OK).await;
    }
    for _ in 0..5 {
        request_assert_code_auth(Method::GET, URL_API, StatusCode::TOO_MANY_REQUESTS).await;
    }
}

#[tokio::test]
async fn test_10_expired_jwt() {
    tokio::time::sleep(Duration::from_secs(2)).await;
    let response = CLIENT
        .request(Method::GET, URL_API)
        .header(AUTHORIZATION, expired_jwt())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn test_11_multiple_or_alter_hosts() {
    request_assert_code(
        Method::GET,
        &format!("{}/hello_world", URL_ALT),
        StatusCode::OK,
    )
    .await;
    request_assert_code_auth(Method::GET, URL_API_ALT, StatusCode::OK).await;
}

#[tokio::test]
async fn test_12_malformed_jwt() {
    let response = CLIENT
        .request(Method::GET, URL_API)
        .header(AUTHORIZATION, mal_formed_jwt())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn test_13_cookie_auth() {
    let refresh_cookie = cookie::CookieBuilder::new("refresh_token", &*REFRESH_TOKEN)
        .expires(time::OffsetDateTime::now_utc().saturating_add(time::Duration::days(30)))
        .domain(".example.com")
        .path("/refresh")
        .secure(true)
        .http_only(true)
        .same_site(cookie::SameSite::Strict)
        .build();
    let response = CLIENT
        .request(Method::POST, URL_REFRESH)
        .header(COOKIE, refresh_cookie.to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let auth = response
        .headers()
        .get(AUTHORIZATION)
        .unwrap()
        .to_str()
        .unwrap();
    let access_token = auth::decode_payload::<auth::RefreshToken>(auth).unwrap();
    assert_eq!(access_token.sub, 666);
    assert_eq!(access_token.ext.jti, "refresh-token-id");
}

#[tokio::test]
async fn test_14_query_auth() {
    let mut url = reqwest::Url::try_from(URL_QUERY_TEST).unwrap();
    let code = gen_jwt_no_bearer();
    url.query_pairs_mut().append_pair("code", &code).finish();
    let response = CLIENT.request(Method::GET, url).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    // assert that code is removed from query string
    assert_eq!(response.text().await.unwrap(), format!("code={code}"));
}

#[tokio::test]
async fn test_15_query_string() {
    const QUERY: &str = "this=is&some=query";
    let url = reqwest::Url::try_from(format!("{}?{}", URL_ALT_QUERY_STRING_TEST, QUERY).as_str())
        .unwrap();
    let response = CLIENT.request(Method::GET, url).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.text().await.unwrap(), QUERY);
}

#[tokio::test]
async fn test_16_body_size_limit() {
    let data = vec![0u8; 2 * 1024 * 1024];
    let response = CLIENT
        .request(Method::POST, format!("{}/drain", URL))
        .body(data)
        .send()
        .await;
    if let Ok(response) = response {
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }
}

#[tokio::test]
async fn test_17_wildcard_prioritized() {
    let url = reqwest::Url::try_from(format!("{}/wildcard/prioritized", URL_ALT).as_str()).unwrap();
    let response = CLIENT.request(Method::GET, url).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.text().await.unwrap(), "wildcard_prioritized");
}

#[tokio::test]
async fn test_18_wildcard_many() {
    let url = reqwest::Url::try_from(format!("{}/wildcard/other", URL_ALT).as_str()).unwrap();
    let response = CLIENT.request(Method::GET, url).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.text().await.unwrap(), "/other");

    let url = reqwest::Url::try_from(
        format!("{}/wildcard/other/even/longer?some=params", URL_ALT).as_str(),
    )
    .unwrap();
    let response = CLIENT.request(Method::GET, url).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.text().await.unwrap(), "/other/even/longer");
}

#[tokio::test]
async fn test_19_body_size_limit_one_byte() {
    let data = vec![0u8; 1];
    let response = CLIENT
        .request(Method::POST, format!("{}/one_byte", URL))
        .body(data)
        .send()
        .await;
    if let Ok(response) = response {
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }
}

#[tokio::test]
async fn test_20_wildcard_rewrite() {
    let url = reqwest::Url::try_from(
        format!("{}/wildcard_rewrite_test/some_path/other", URL_ALT).as_str(),
    )
    .unwrap();
    let response = CLIENT.request(Method::GET, url).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.text().await.unwrap(), "/other");

    let url = reqwest::Url::try_from(
        format!(
            "{}/wildcard_rewrite_test/some_path/other/even/longer?some=params",
            URL_ALT
        )
        .as_str(),
    )
    .unwrap();
    let response = CLIENT.request(Method::GET, url).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.text().await.unwrap(), "/other/even/longer");
}

#[tokio::test]
async fn test_99_http_request_invalid() {
    let result = CLIENT
        .request(Method::GET, "http://example.com:8443")
        .send()
        .await;
    assert!(result.is_err())
}
