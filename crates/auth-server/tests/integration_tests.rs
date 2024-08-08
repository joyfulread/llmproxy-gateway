use cookie::Cookie;
use reqwest::header::COOKIE;
use reqwest::redirect::Policy;
use reqwest::Client;
use serde::Serialize;
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use tokio::spawn;
use tokio::time::sleep;

pub const GATEWAY_ADDR: SocketAddr =
    SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(127, 0, 0, 1), 8443));
pub const CA_CERT: &str = "../../certs/ca.crt";
const N_THREADS: usize = 20;
const TEST_DATA_CSV: &str = "tests/Test Data.csv";
const AUTH_SERVER_URL: &str = "https://auth.example.com:8443";
const MOCK_SERVER_URL: &str = "https://www.example.com:8443";
static REFRESH_TOKENS: LazyLock<Mutex<HashMap<String, String>>> =
    LazyLock::new(|| Default::default());
static ACCESS_TOKENS: LazyLock<Mutex<HashMap<String, String>>> =
    LazyLock::new(|| Default::default());
const REFRESH_TOKEN: &str = "refresh_token";

#[derive(Serialize)]
struct Cred<'a> {
    email: &'a str,
    password: &'a str,
}

fn client() -> reqwest::Client {
    let cert_bytes = std::fs::read(CA_CERT).unwrap();
    let cert = reqwest::Certificate::from_pem(&cert_bytes).unwrap();
    reqwest::ClientBuilder::new()
        .resolve("auth.example.com", GATEWAY_ADDR)
        .resolve("www.example.com", GATEWAY_ADDR)
        // .http1_only()
        .pool_max_idle_per_host(0)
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

        let mut i = 0;
        for data in thread_data {
            let client = client();
            sleep(Duration::from_secs_f32(0.1 * i as f32)).await;
            let handle = spawn(test_normal_flow(client, data));
            handles.push(handle);
            i += 1;
        }

        for handle in handles {
            handle.await.unwrap();
        }
    });

    println!("All tests passed!");
}

async fn test_normal_flow(client: Client, test_data: HashMap<String, String>) {
    for (email, password) in test_data {
        // sign up
        test_signup(&email, &password, &client).await;
        // test access
        test_access(&email, &client).await;
        // sign in
        test_signin(&email, &password, &client).await;
        // test access
        test_access(&email, &client).await;

        sleep(Duration::from_secs(6)).await;
        // access token timeout
        test_access_should_fail(&email, &client, 401).await;

        // refresh access token
        test_refresh(&email, &client).await;
        // should access
        test_access(&email, &client).await;

        sleep(Duration::from_secs(4)).await;
        // refresh token expired
        test_refresh_should_fail(&email, &client, 401).await;
        // sign in again
        test_signin(&email, &password, &client).await;
        test_access(&email, &client).await;

        // should be able to refresh
        sleep(Duration::from_secs(2)).await;
        test_refresh(&email, &client).await;
        test_access(&email, &client).await;
        test_access(&email, &client).await;

        // deny frequent access: 503
        test_refresh_too_frequent(&email, &client).await;
    }
}

async fn load_test_data(file_path: &str) -> HashMap<String, String> {
    let file = tokio::fs::read_to_string(file_path).await.unwrap();

    let mut test_data = HashMap::new();
    for line in file.split('\n') {
        let mut it = line.splitn(3, ',');
        it.next();
        if let (Some(email), Some(password)) = (it.next(), it.next()) {
            test_data.insert(email.to_string(), password.to_string());
        }
    }
    test_data
}

async fn test_signup(email: &str, password: &str, client: &Client) {
    let url = format!("{}/signup", MOCK_SERVER_URL);
    let response = client
        .post(&url)
        .json(&Cred { email, password })
        .send()
        .await
        .unwrap();

    response.error_for_status_ref().unwrap();
    let cookies = response.cookies();
    for cookie in cookies {
        if cookie.name() == REFRESH_TOKEN {
            REFRESH_TOKENS
                .lock()
                .unwrap()
                .insert(email.to_string(), cookie.value().to_string());
        }
    }
    let access_token = response.text().await.unwrap();
    ACCESS_TOKENS
        .lock()
        .unwrap()
        .insert(email.to_string(), access_token.to_string());
    println!("OK sign up");
}

async fn test_signin(email: &str, password: &str, client: &Client) {
    let url = format!("{}/signin", MOCK_SERVER_URL);
    let response = client
        .post(&url)
        .json(&Cred { email, password })
        .send()
        .await
        .unwrap();

    response.error_for_status_ref().unwrap();
    let cookies = response.cookies();
    for cookie in cookies {
        if cookie.name() == REFRESH_TOKEN {
            REFRESH_TOKENS
                .lock()
                .unwrap()
                .insert(email.to_string(), cookie.value().to_string());
        }
    }
    let access_token = response.text().await.unwrap();
    ACCESS_TOKENS
        .lock()
        .unwrap()
        .insert(email.to_string(), access_token.to_string());
    println!("OK sign in");
}

async fn test_access(email: &str, client: &Client) {
    let url = MOCK_SERVER_URL.to_string();
    let access_token = ACCESS_TOKENS.lock().unwrap().get(email).unwrap().clone();
    let response = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", access_token))
        .send()
        .await
        .unwrap();

    response.error_for_status_ref().unwrap();
    println!("OK access {}", response.text().await.unwrap());
}

async fn test_refresh(email: &str, client: &Client) {
    let url = format!("{}/refresh", AUTH_SERVER_URL);
    let refresh_token = REFRESH_TOKENS.lock().unwrap().get(email).unwrap().clone();
    let cookie = Cookie::new(REFRESH_TOKEN, refresh_token)
        .encoded()
        .to_string();
    let response = client
        .post(&url)
        .header(COOKIE, cookie)
        .send()
        .await
        .unwrap();

    response.error_for_status_ref().unwrap();
    let access_token = response.text().await.unwrap();
    ACCESS_TOKENS
        .lock()
        .unwrap()
        .insert(email.to_string(), access_token.to_string());
    println!("OK refresh {}", access_token);
}

async fn test_access_should_fail(email: &str, client: &Client, expected_code: u16) {
    let url = MOCK_SERVER_URL.to_string();
    let access_token = ACCESS_TOKENS.lock().unwrap().get(email).unwrap().clone();
    let response = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", access_token))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), expected_code);
    println!("OK access denied")
}

async fn test_refresh_should_fail(email: &str, client: &Client, expected_code: u16) {
    let url = format!("{}/refresh", AUTH_SERVER_URL);
    let refresh_token = REFRESH_TOKENS.lock().unwrap().get(email).unwrap().clone();
    let cookie = Cookie::new(REFRESH_TOKEN, refresh_token)
        .encoded()
        .to_string();

    let response = client
        .post(&url)
        .header(COOKIE, cookie)
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), expected_code);
    println!("OK refresh denied");
}

async fn test_refresh_too_frequent(email: &str, client: &Client) {
    let url = format!("{}/refresh", AUTH_SERVER_URL);
    let refresh_token = REFRESH_TOKENS.lock().unwrap().get(email).unwrap().clone();
    let cookie = Cookie::new(REFRESH_TOKEN, refresh_token)
        .encoded()
        .to_string();
    let _ = client
        .post(&url)
        .header(COOKIE, cookie.clone())
        .send()
        .await;

    let response = client
        .post(&url)
        .header(COOKIE, cookie)
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), 503);
    println!("OK refresh denied");
}

fn split_dict<K, V>(input_dict: HashMap<K, V>, n: usize) -> Vec<HashMap<K, V>>
where
    K: std::cmp::Eq + std::hash::Hash + Clone,
    V: Clone,
{
    if n == 0 {
        panic!("Number of splits must be a positive integer.");
    }

    let items: Vec<(K, V)> = input_dict.into_iter().collect();
    let total_items = items.len();

    let chunk_size = total_items / n;
    let remainder = total_items % n;

    let mut result = Vec::new();
    let mut start = 0;

    for i in 0..n {
        let end = start + chunk_size + if i < remainder { 1 } else { 0 };
        let part_dict: HashMap<K, V> = items[start..end].iter().cloned().collect();
        result.push(part_dict);
        start = end;
    }

    result
}
