mod common;
use common::*;

#[tokio::test]
async fn test_basic_connectivity_tls() {
    let url = "https://example.com:8080/";
    let client = client().await;
    let response = client.get(url).send().await.unwrap();
    println!(
        "{}:{:?}",
        response.status().as_str(),
        response.status().canonical_reason()
    );
    assert!(response.status().is_success());
    assert_eq!(response.text().await.unwrap(), "hello world")
}
