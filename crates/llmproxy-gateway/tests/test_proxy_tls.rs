mod common;
use common::*;
use http::{header::AUTHORIZATION, Method};

const URL: &str = "https://example.com:8080";
const URL_API: &str = "https://example.com:8080/api";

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
