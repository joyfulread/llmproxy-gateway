mod common;
use common::*;
use http::{header::AUTHORIZATION, Method, StatusCode};

const URL: &str = "http://example.com:8080";
const URL_API: &str = "http://example.com:8080/api";

async fn request_root(method: Method, expect: &str) {
    let response = CLIENT.request(method, URL).send().await.unwrap();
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
    assert_eq!(auth, "666");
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
    request_assert_code(Method::DELETE, URL, StatusCode::METHOD_NOT_ALLOWED).await;
    request_assert_code(Method::PUT, URL, StatusCode::METHOD_NOT_ALLOWED).await;
    request_assert_code(Method::TRACE, URL, StatusCode::METHOD_NOT_ALLOWED).await;
}

#[tokio::test]
async fn test_05_not_found() {
    request_assert_code(Method::GET, &format!("{}/not", URL), StatusCode::NOT_FOUND).await;
    request_assert_code(
        Method::GET,
        &format!("{}/not_found", URL),
        StatusCode::NOT_FOUND,
    )
    .await;
}

//
// ### 4. Rate Limits
// - **Test IP rate limits for the root endpoint ("/")—should be 10 requests per second per IP.**
// - **Test user ID rate limits for the root endpoint ("/")—should be 15 requests per second per user.**
// - **Test IP rate limits for the API endpoint ("/api")—should be 20 requests per second per IP.**
// - **Test user ID rate limits for the API endpoint ("/api")—should be 30 requests per second per user.**
//
// ### 7. Load Balancing
// - **Test that if one of the root upstreams fails, requests are still routed to the remaining healthy upstreams.**
