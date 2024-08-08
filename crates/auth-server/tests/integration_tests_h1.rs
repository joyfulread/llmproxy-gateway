mod common;
use common::*;
use reqwest::redirect::Policy;
use std::time::Duration;
use tokio::{spawn, time::sleep};

fn client() -> reqwest::Client {
    let cert_bytes = std::fs::read(CA_CERT).unwrap();
    let cert = reqwest::Certificate::from_pem(&cert_bytes).unwrap();
    reqwest::ClientBuilder::new()
        .resolve("auth.example.com", GATEWAY_ADDR)
        .resolve("www.example.com", GATEWAY_ADDR)
        .http1_only()
        .redirect(Policy::limited(5))
        .add_root_certificate(cert)
        .no_proxy()
        .build()
        .unwrap()
}

#[test]
fn test_auth_server() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();

    rt.block_on(async {
        let test_data = load_test_data(TEST_DATA_CSV).await;
        let thread_data = split_dict(test_data, N_THREADS);

        println!("Running all tests...");

        let mut handles = Vec::new();

        for (i, data) in thread_data.into_iter().enumerate() {
            let client = client();
            sleep(Duration::from_secs_f32(0.1 * i as f32)).await;
            let handle = spawn(test_normal_flow(client, data));
            handles.push(handle);
        }

        for handle in handles {
            handle.await.unwrap();
        }
    });

    println!("All tests passed!");
}
