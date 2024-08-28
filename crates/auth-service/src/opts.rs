use clap::Parser;
use email_service::lettre::message::Mailbox;
use hyper::Uri;
use net_parse::{deserialize_uri, SocketAddr};
use serde::Deserialize;
use std::path::PathBuf;

use crate::is_valid::PasswordConfig;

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
    /// APIs to interact with db
    #[serde(deserialize_with = "deserialize_uri")]
    pub db_query_email: Uri,
    #[serde(deserialize_with = "deserialize_uri")]
    pub db_query_email_password: Uri,
    #[serde(deserialize_with = "deserialize_uri")]
    pub db_signup_email_password: Uri,

    /// email query
    pub email_service_addr: SocketAddr,
    /// API to send email
    #[serde(deserialize_with = "deserialize_uri")]
    pub email_service_uri: Uri,
    /// format: Some Name <user@domain.tld>
    pub support_mailbox: Mailbox,
    /// verification code valid duration (seconds)
    pub verification_code_valid_duration: u64,
    pub verification_code_length: usize,

    pub captcha_endpoint: reqwest::Url,
    /// path to the secret key
    pub captcha_secret: String,
    /// accepted host names
    pub captcha_expected_hostnames: Vec<String>,

    /// auth sign in url (redirected to)
    #[serde(deserialize_with = "deserialize_uri")]
    pub auth_signin: Uri,
    /// sign in private key
    pub auth_private_key: PathBuf,
    /// sign in challenge valid for seconds
    #[serde(default = "default_signin_challenge_valid_for")]
    pub signin_challenge_valid_for: u64,
    /// password config
    pub password_config: PasswordConfig,

    /// redis for k-v store.
    pub redis: String,
    /// number of workers
    #[serde(default = "default_workers")]
    pub workers: usize,
}

fn default_signin_challenge_valid_for() -> u64 {
    10
}

fn default_workers() -> usize {
    2
}
