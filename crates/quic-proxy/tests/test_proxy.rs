use eventsource_stream::Eventsource;
use futures::StreamExt;
use http_body_util::{BodyExt, Full};
use hyper::{body::Bytes, StatusCode, Version};
use quic_proxy::{
    client::{proxy_client, tls_client_config, ProxyClient, ProxyClientConfig},
    quic::client::{quinn_client, quinn_client_config, ClientAuthConfig},
    HttpClient as _,
};
use quinn::{rustls, Endpoint};
use serde::Deserialize;
use std::{
    sync::{Arc, LazyLock},
    time::Duration,
};
use subprocess::{Exec, Popen};
use tokio::{runtime, time::sleep};

static QUIC_CONFIG: LazyLock<quinn::ClientConfig> = LazyLock::new(|| {
    quinn_client_config(ClientAuthConfig {
        key: "../../certs/example.com.key".into(),
        cert: "../../certs/example.com.crt".into(),
    })
    .unwrap()
});
static RUNTIME: LazyLock<runtime::Runtime> = LazyLock::new(|| {
    runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap()
});
static EP: LazyLock<Endpoint> = LazyLock::new(|| quinn_client().unwrap());
static PROXY_CLIENT_CONFIG: LazyLock<ProxyClientConfig> =
    LazyLock::new(|| client_config("httpbin.org"));
static PROXY_CLIENT_CONFIG_2: LazyLock<ProxyClientConfig> =
    LazyLock::new(|| client_config("nghttp2.org"));
static PROXY_CLIENT_CONFIG_3: LazyLock<ProxyClientConfig> =
    LazyLock::new(|| client_config("postman-echo.com"));
static TLS_CONFIG: LazyLock<Arc<rustls::ClientConfig>> = LazyLock::new(tls_client_config);

fn client_config(host: &str) -> ProxyClientConfig {
    ProxyClientConfig {
        proxy_server_addr: "127.0.0.1:8090".parse().unwrap(),
        proxy_server_name: "proxy-1.example.com".try_into().unwrap(),
        target_host: host.try_into().unwrap(),
        target_port: 443,
        connection_config: Default::default(),
    }
}

async fn create_client(ep: &Endpoint, pcc: &ProxyClientConfig) -> ProxyClient<Full<Bytes>> {
    proxy_client(ep, QUIC_CONFIG.clone(), pcc.clone(), TLS_CONFIG.clone())
        .await
        .unwrap()
}

#[derive(Deserialize)]
struct HttpBinGet {
    url: String,
}

struct Server(Popen);

impl Drop for Server {
    fn drop(&mut self) {
        println!("Killing server");
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

fn run_server() -> Server {
    let popen = Exec::cmd("../../target/release/quic-proxy-server")
        .arg("-c")
        .arg("configs/test_server_config.yaml")
        .env("RUST_LOG", "INFO")
        .popen()
        .unwrap();
    std::thread::sleep(Duration::from_secs(1));
    Server(popen)
}

#[test]
fn test_main() {
    env_logger::init();

    let mut server = Some(run_server());

    println!("Running: test_proxy_1");
    test_proxy_1();
    println!("Running: test_proxy_2");
    test_proxy_2();
    println!("Running: test_proxy_3");
    test_proxy_3();

    println!("Testing QUIC server restart");
    RUNTIME.block_on(async move {
        let client = create_client(&EP, &PROXY_CLIENT_CONFIG).await;
        let response = client
            .get("https://httpbin.org/get".try_into().unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.version(), Version::HTTP_2);

        let server_drop = server.take();

        // shutdown server
        println!("Terminating server");
        RUNTIME
            .spawn_blocking(move || {
                server_drop.unwrap().0.kill().unwrap();
            })
            .await
            .unwrap();

        // wait until disconnection is detected.
        sleep(Duration::from_secs(2)).await;

        let err_resp = client
            .get("https://httpbin.org/get".try_into().unwrap())
            .await;
        println!("Error response after disconnection: {:?}", err_resp);
        assert!(err_resp.is_err());

        // restarting server
        println!("Restarting server");
        let new_server = RUNTIME.spawn_blocking(run_server).await.unwrap();
        server.replace(new_server);

        // ensure that reconnection has happened.
        sleep(Duration::from_secs(3)).await;

        println!("Request test after restart");
        let response = client
            .get("https://httpbin.org/get".try_into().unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.version(), Version::HTTP_2);
        let mut body = response.into_body().into_data_stream();
        let mut all_bytes = Vec::new();
        while let Some(Ok(bytes)) = body.next().await {
            all_bytes.extend(bytes);
        }
        let http_bin_get: HttpBinGet = serde_json::from_slice(&all_bytes).unwrap();
        assert_eq!(http_bin_get.url, "https://httpbin.org/get");
        drop(body);
        drop(client);
        EP.wait_idle().await;
    });
}

fn test_proxy_1() {
    RUNTIME.block_on(async {
        let client = create_client(&EP, &PROXY_CLIENT_CONFIG).await;
        let response = client
            .get("https://httpbin.org/get".try_into().unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.version(), Version::HTTP_2);
        let mut body = response.into_body().into_data_stream();
        let mut all_bytes = Vec::new();
        while let Some(Ok(bytes)) = body.next().await {
            all_bytes.extend(bytes);
        }
        let http_bin_get: HttpBinGet = serde_json::from_slice(&all_bytes).unwrap();
        assert_eq!(http_bin_get.url, "https://httpbin.org/get");
        drop(body);
        drop(client);
        EP.wait_idle().await;
    });
}

fn test_proxy_2() {
    RUNTIME.block_on(async {
        let client = create_client(&EP, &PROXY_CLIENT_CONFIG_2).await;
        let response = client
            .get("https://nghttp2.org/httpbin/get".try_into().unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.version(), Version::HTTP_2);
        let mut body = response.into_body().into_data_stream();
        let mut all_bytes = Vec::new();
        while let Some(Ok(bytes)) = body.next().await {
            all_bytes.extend(bytes);
        }
        let http_bin_get: HttpBinGet = serde_json::from_slice(&all_bytes).unwrap();
        assert_eq!(http_bin_get.url, "https://nghttp2.org/httpbin/get");
        drop(body);
        drop(client);
        EP.wait_idle().await;
    });
}

fn test_proxy_3() {
    RUNTIME.block_on(async {
        let client = create_client(&EP, &PROXY_CLIENT_CONFIG_3).await;
        let response = client
            .get("https://postman-echo.com/get".try_into().unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.version(), Version::HTTP_2);
        let mut body = response.into_body().into_data_stream();
        let mut all_bytes = Vec::new();
        while let Some(Ok(bytes)) = body.next().await {
            all_bytes.extend(bytes);
        }
        let http_bin_get: HttpBinGet = serde_json::from_slice(&all_bytes).unwrap();
        assert!(http_bin_get.url.contains("postman-echo.com/get"));
        drop(body);

        let response = client
            .get(
                "https://postman-echo.com/server-events/5"
                    .try_into()
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.version(), Version::HTTP_2);
        let mut events = response.into_body().into_data_stream().eventsource();

        let mut count = 1;
        while let Some(Ok(event)) = events.next().await {
            assert_eq!(event.id, count.to_string());
            count += 1;
        }
        drop(events);
        drop(client);
        EP.wait_idle().await;
    });
}
