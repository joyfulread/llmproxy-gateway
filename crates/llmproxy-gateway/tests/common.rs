#![allow(dead_code)]
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};

const GATEWAY_ADDR: SocketAddr =
    SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(127, 0, 0, 1), 8080));
const CA_CERT: &str = "../../certs/ca.crt";

pub async fn client() -> reqwest::Client {
    let cert_bytes = tokio::fs::read(CA_CERT).await.unwrap();
    let cert = reqwest::Certificate::from_pem(&cert_bytes).unwrap();
    reqwest::ClientBuilder::new()
        .resolve("example.com", GATEWAY_ADDR)
        .tls_built_in_root_certs(false)
        .add_root_certificate(cert)
        .no_proxy()
        .build()
        .unwrap()
}

// TODO: debug unix socks axum server error
// TODO: load balancing
// TODO: other tests
// TODO: ci update
// TODO: clippy everything

// ### 1. Basic Connectivity
// - **Test that the server starts and listens on the specified non-TLS address.**
// - **Test that the server starts and listens on the specified TLS address.**
// - **Verify root endpoint ("/") routes to the correct backend and returns the expected response.**
// - **Verify API endpoint ("/api") routes to the correct backend and returns the expected response.**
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
// ### 5. Authentication
// - **Verify that the root endpoint ("/") does not require JWT authentication.**
// - **Verify that the API endpoint ("/api") requires JWT authentication.**
//     - **Test access with a valid JWT token.**
//     - **Test access with an invalid JWT token.**
//     - **Test access without any JWT token.**
//
// ### 7. Load Balancing
// - **Verify that requests to the root endpoint ("/") are distributed across the configured upstreams according to their weights.**
// - **Test that if one of the root upstreams fails, requests are still routed to the remaining healthy upstreams.**
