use futures::StreamExt;
use http_body_util::{BodyExt, Full};
use hyper::{body::Bytes, StatusCode};
use quic_proxy::{
    client::{proxy_client, tls_client_config, ProxyClient, ProxyClientConfig},
    quic::client::{quinn_client, quinn_client_config, ClientAuthConfig},
};
use quinn::{rustls, Endpoint};
use serde::Deserialize;
use std::sync::{Arc, LazyLock};

static QUIC_CONFIG: LazyLock<quinn::ClientConfig> = LazyLock::new(|| {
    quinn_client_config(ClientAuthConfig {
        key: "../../certs/example.com.key".into(),
        cert: "../../certs/example.com.crt".into(),
    })
    .unwrap()
});
static ENDPOINT: LazyLock<Endpoint> = LazyLock::new(|| quinn_client().unwrap());
static PROXY_CLIENT_CONFIG: LazyLock<ProxyClientConfig> = LazyLock::new(|| client_config());
static TLS_CONFIG: LazyLock<Arc<rustls::ClientConfig>> = LazyLock::new(|| tls_client_config());

fn client_config() -> ProxyClientConfig {
    ProxyClientConfig {
        proxy_server_addr: "127.0.0.1:8090".parse().unwrap(),
        proxy_server_name: "proxy-1.example.com".into(),
        target_host: "httpbin.org".try_into().unwrap(),
        target_port: 443,
        connection_config: Default::default(),
    }
}

async fn create_client() -> ProxyClient<Full<Bytes>> {
    proxy_client(
        &ENDPOINT,
        QUIC_CONFIG.clone(),
        PROXY_CLIENT_CONFIG.clone(),
        TLS_CONFIG.clone(),
    )
    .await
    .unwrap()
}

#[derive(Deserialize)]
struct HttpBinGet {
    url: String,
}

#[tokio::test]
async fn test_proxy() {
    let client = create_client().await;
    let response = client
        .get("https://httpbin.org/get".try_into().unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let mut body = response.into_body().into_data_stream();
    let mut all_bytes = Vec::new();
    while let Some(Ok(bytes)) = body.next().await {
        all_bytes.extend(bytes);
    }
    let http_bin_get: HttpBinGet = serde_json::from_slice(&all_bytes).unwrap();
    assert_eq!(http_bin_get.url, "https://httpbin.org/get");
}
