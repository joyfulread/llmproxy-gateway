use crate::defaults::*;
use http::{uri::Scheme, Uri};
use net_parse::{EndpointMatch, EndpointPath, Host, SocketAddr};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    str::FromStr,
};

#[derive(Deserialize, Debug)]
#[allow(dead_code)]
#[serde(deny_unknown_fields)]
pub struct ProxyConfigFile {
    /// config file version (not used for the moment)
    pub version: u32,
    /// Services, mapping from name to service configuration.
    #[serde(with = "serde_with::rust::maps_duplicate_key_is_error")]
    pub services: BTreeMap<String, ServiceConfig>,
    /// The mapping from a string identifier
    /// to the upstream backends.
    /// Required.
    #[serde(with = "serde_with::rust::maps_duplicate_key_is_error")]
    pub backends: BTreeMap<String, BackEndGroup>,
    /// Prometheus metrics scraping address.
    pub prometheus: Option<std::net::SocketAddr>,
    /// Sentry DSN for error reporting.
    pub sentry: Option<SentryUri>,
}

/// Configuration for proxy settings, including host mappings and endpoint definitions.
#[derive(Deserialize, Debug)]
#[allow(dead_code)]
#[serde(deny_unknown_fields)]
pub struct ServiceConfig {
    /// The list of hosts and their endpoints.
    /// Host name should be pure domain name without scheme, port, path or query.
    /// Required.
    #[serde(with = "serde_with::rust::maps_duplicate_key_is_error")]
    pub hosts: BTreeMap<Host, EndpointsConfig>,
    /// Tls and listening address configuration.
    /// When no tls is specified, the address can be unix socket.
    /// Required.
    pub listen: ListenConfig,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct BackEndGroup {
    /// Load balancing if there are multiple upstreams.
    /// This list cannot be empty.
    /// The addresses support both tcp socksts and unix sockets.
    /// Example: unix:/tmp/server.socket, /tmp/server2.socket, 127.0.0.1:8080.
    /// Required.
    pub up_streams: Vec<UpStream>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct UpStream {
    pub addr: SocketAddr,
    #[serde(default = "default_load_balancing_weight")]
    pub weight: usize,
}

#[derive(Deserialize, Debug)]
#[serde(untagged)]
#[serde(deny_unknown_fields)]
pub enum ListenConfig {
    Tls {
        /// Tcp address for tls.
        addr: std::net::SocketAddr,
        /// Whether to enable http2.
        #[serde(default = "default_enable_h2")]
        enable_h2: bool,
        /// Tls certificate chain path.
        cert_path: PathBuf,
        /// Tls private key path.
        key_path: PathBuf,
    },
    NoTls {
        /// Tcp or unix socket address.
        addr: SocketAddr,
        /// Whether to use h2c for HTTP.
        #[serde(default = "default_h2c")]
        h2c: bool,
    },
}

#[derive(Deserialize, Debug)]
#[serde(try_from = "&str")]
pub struct SentryUri(pub String);

impl TryFrom<&str> for SentryUri {
    type Error = &'static str;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        let Ok(uri) = Uri::try_from(value) else {
            return Err("invalid Sentry uri");
        };
        if uri.scheme().is_some_and(|scheme| scheme == &Scheme::HTTPS) {
            Ok(Self(uri.to_string()))
        } else {
            Err("Sentry uri should be `https://`")
        }
    }
}

impl ProxyConfigFile {
    pub fn load<P: AsRef<Path>>(path: P) -> Result<Self, String> {
        let config_file = std::fs::read(&path).map_err(|e| {
            format!(
                "error reading proxy config `{}`: {}",
                path.as_ref().display(),
                e
            )
        })?;
        serde_yml::from_slice(&config_file).map_err(|e| {
            format!(
                "error parsing proxy config `{}`: {}",
                path.as_ref().display(),
                e
            )
        })
    }
}

/// Configuration for endpoints associated with a host.
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct EndpointsConfig {
    /// jwt public key path for verifying jwt token.
    pub jwt_public_key: Option<PathBuf>,
    /// list of endpoints for the host.
    pub endpoints: Vec<EndpointConfig>,
    /// alternative hostnames.
    #[serde(default)]
    pub alternative_hostnames: Vec<Host>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
#[serde(tag = "type")]
pub enum AuthMethod {
    /// Authentication by cookie.
    #[serde(rename = "cookie")]
    Cookie { name: String },
    /// Authentication by query string code.
    #[serde(rename = "query")]
    Query { name: String },
    /// By `AUTHENTICATION` header.
    #[serde(rename = "bearer")]
    Bearer,
}

/// Configuration for individual endpoint, including load balancing and rate limits.
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct EndpointConfig {
    /// The path matcher of this endpoint.
    pub path: EndpointMatch,
    /// The identifier of the backend as defined in the backends section.
    pub backend: String,
    /// Methods allowed.
    /// Empty list means all methods are allowed.
    /// Example: ["GET", "POST"].
    pub methods_allowed: HashSet<Method>,
    /// Rewrite request path.
    /// This will rewrite downstream request path.
    /// Not allowed when path is a match `*` kind.
    #[serde(default)]
    pub rewrite_path: Option<EndpointMatch>,
    /// Alternative paths to the endpoint.
    /// Useful for dealing with trailing slash.
    /// Not allowed when path is a match `*` kind.
    #[serde(default)]
    pub alternative_paths: Vec<EndpointPath>,
    /// Rate limit for the endpoint in requests per second by ip.
    /// You may want to raise this higher for private APIs.
    /// Note that this sums up all methods allowed.
    /// Default: 5.
    #[serde(default = "default_rate_limit")]
    pub ip_rate_limit: Option<RateLimitConfig>,
    /// Rate limit for the endpoint in requests per second by user id.
    /// Note that this sums up all methods allowed.
    /// Default: 5.
    #[serde(default = "default_rate_limit")]
    pub user_id_rate_limit: Option<RateLimitConfig>,
    /// Whether the endpoint is public and does not require authentication.
    /// Default: Some(AuthMethod::AuthHeader).
    #[serde(default = "default_auth")]
    pub auth: Option<AuthMethod>,
    /// Override the host level jwt public key.
    /// Default: None.
    #[serde(default)]
    pub jwt_public_key: Option<PathBuf>,
    /// Default body size limit in bytes.
    /// Set to 0 to require empty body.
    /// Set to null to disable limit.
    /// Default: 1KB.
    #[serde(default = "default_body_size_limit")]
    pub body_size_limit: Option<usize>,
    /// Default read timeout.
    /// Default: 5 seconds.
    #[serde(default = "default_read_timeout")]
    pub read_timeout: Option<u64>,
    /// Default write timeout.
    /// Default: 5 seconds.
    #[serde(default = "default_write_timeout")]
    pub write_timeout: Option<u64>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct RateLimitConfig {
    pub limit: isize,
    #[serde(default = "default_rate_limit_duration")]
    pub duration: u64,
}

#[derive(Deserialize, Hash, PartialEq, Eq, Debug)]
#[serde(try_from = "&str")]
pub struct Method(pub http::Method);

impl TryFrom<&str> for Method {
    type Error = &'static str;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        let inner = http::Method::from_str(value).map_err(|_| "invalid method")?;
        Ok(Method(inner))
    }
}
