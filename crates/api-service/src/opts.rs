use clap::Parser;
use email_service::lettre::message::Mailbox;
use hyper::Uri;
use net_parse::{deserialize_uri, SocketAddr};
use serde::Deserialize;
use std::{path::PathBuf, thread::available_parallelism};

#[derive(Parser, Debug)]
#[clap(name = "basic", long_about = None)]
pub struct Opts {
    /// Path to the configuration file.
    #[clap(short, long)]
    pub config_file: PathBuf,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The binding address for auth-server.
    pub bind: SocketAddr,
    /// downstream db query
    pub db_query_addr: SocketAddr,
    /// email service
    pub email_service_addr: SocketAddr,
    /// format: Some Name <user@domain.tld>
    pub support_mailbox: Mailbox,
    /// api key secret key
    pub api_key_secret: PathBuf,
    /// delete api key cooldown
    pub delete_apikey_cooldown: PathBuf,
    /// payment
    pub payment_config: PathBuf,
    /// payment create order api uri
    #[serde(deserialize_with = "deserialize_uri")]
    pub payment_create_order: Uri,
    /// payment create order api uri
    #[serde(deserialize_with = "deserialize_uri")]
    pub payment_create_order_mobile: Uri,
    /// payment callback uri
    #[serde(deserialize_with = "deserialize_uri")]
    pub payment_callback: Uri,
    /// policies
    pub service_fee_policy: PathBuf,
    /// workers
    #[serde(default = "default_workers")]
    pub workers: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaymentConfig {
    pub h5_zhifu: H5ZhiFu,
    pub exchange_rate_api_key: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct H5ZhiFu {
    pub app_id: u64,
    pub app_secret: String,
}

fn default_workers() -> usize {
    available_parallelism().unwrap().into()
}
