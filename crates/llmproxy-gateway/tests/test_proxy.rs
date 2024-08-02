use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};

const GATEWAY_ADDR: SocketAddr =
    SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(127, 0, 0, 1), 8080));
const CA_CERT: &str = "../../certs/ca.crt";

async fn client() -> reqwest::Client {
    let cert_bytes = tokio::fs::read(CA_CERT).await.unwrap();
    let cert = reqwest::Certificate::from_pem(&cert_bytes).unwrap();
    reqwest::ClientBuilder::new()
        .resolve("example.com", GATEWAY_ADDR)
        .add_root_certificate(cert)
        .no_proxy()
        .build()
        .unwrap()
}

#[tokio::test]
async fn test_basic_connectivity() {
    let url = "http://example.com:8080/";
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
