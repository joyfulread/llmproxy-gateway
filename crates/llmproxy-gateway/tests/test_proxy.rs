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

#[tokio::test]
async fn test_00_basic_connectivity() {
    request_root(Method::GET, "0").await
}

/// weight 2, 1
#[tokio::test]
async fn test_01_load_balancing() {
    request_root(Method::GET, "0").await;
    request_root(Method::GET, "1").await;

    request_root(Method::GET, "1").await;

    request_root(Method::GET, "2").await;
    request_root(Method::GET, "3").await;

    request_root(Method::GET, "2").await;

    request_root(Method::GET, "4").await;
    request_root(Method::GET, "5").await;

    request_root(Method::GET, "3").await;

    request_root(Method::GET, "6").await;
    request_root(Method::GET, "7").await;
}

#[tokio::test]
async fn test_02_api_authentication() {
    request_api(Method::GET, "0").await;
    request_api(Method::GET, "1").await;
    request_api(Method::GET, "2").await;
}

#[tokio::test]
async fn test_03_api_invalid_authentication() {
    request_api_no_auth(Method::GET).await;
    request_api_invalid_auth(Method::GET).await;
}

//
// ### 3. Allowed Methods
// - **Test that the root endpoint ("/") allows only GET and POST methods.**
// - **Test that other methods (e.g., PUT, DELETE) on the root endpoint ("/") return a 405 Method Not Allowed.**
// - **Test that the API endpoint ("/api") allows all HTTP methods.**
//
// ### 4. Rate Limits
// - **Test IP rate limits for the root endpoint ("/")—should be 10 requests per second per IP.**
// - **Test user ID rate limits for the root endpoint ("/")—should be 15 requests per second per user.**
// - **Test IP rate limits for the API endpoint ("/api")—should be 20 requests per second per IP.**
// - **Test user ID rate limits for the API endpoint ("/api")—should be 30 requests per second per user.**
//
// ### 7. Load Balancing
// - **Test that if one of the root upstreams fails, requests are still routed to the remaining healthy upstreams.**
