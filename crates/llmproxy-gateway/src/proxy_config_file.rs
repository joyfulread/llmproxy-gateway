use crate::defaults::*;
use http::{uri::Scheme, Uri};
use pingora_core::protocols::l4::socket::SocketAddr;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashSet},
    ops::Deref,
    path::{Path, PathBuf},
    str::FromStr,
};

/// Configuration for proxy settings, including host mappings and endpoint definitions.
#[derive(Deserialize, Debug)]
#[allow(dead_code)]
#[serde(deny_unknown_fields)]
pub struct ProxyConfigFile {
    /// config file version
    pub version: u32,
    /// The mapping from a string identifier
    /// to the upstream backends.
    /// Required.
    #[serde(with = "serde_with::rust::maps_duplicate_key_is_error")]
    pub backends: BTreeMap<String, BackEndGroup>,
    /// The list of hosts and their endpoints.
    /// Host name should be pure domain name without scheme, port, path or query.
    /// Required.
    #[serde(with = "serde_with::rust::maps_duplicate_key_is_error")]
    pub hosts: BTreeMap<Host, EndpointsConfig>,
    /// Tls and listening address configuration.
    /// When no tls is specified, the address can be unix socket.
    /// Required.
    pub listen: ListenConfig,
    /// Prometheus metrics scraping address.
    pub prometheus: Option<std::net::SocketAddr>,
    /// Sentry DSN for error reporting.
    pub sentry: Option<SentryUri>,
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
    /// Health check endpoint for the upstreams.
    /// Examples: /_health.
    /// Default: None.
    pub health_check: Option<EndpointPath>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct UpStream {
    pub addr: SocketAddrConfig,
    #[serde(default = "default_load_balancing_weight")]
    pub weight: Option<usize>,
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
        addr: SocketAddrConfig,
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

/// Represents a host in the proxy configuration.
#[derive(Deserialize, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[serde(try_from = "&str")]
pub struct Host(pub String);

impl Deref for Host {
    type Target = String;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl TryFrom<&str> for Host {
    type Error = &'static str;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        let Ok(uri) = Uri::try_from(value) else {
            return Err("invalid host format");
        };
        if uri.scheme().is_some() {
            return Err("host should not contain schema");
        }
        if uri.path_and_query().is_some() {
            return Err("host should not contain path or query");
        }
        let Some(host) = uri.host() else {
            return Err("host should not be empty");
        };
        Ok(Self(host.to_string()))
    }
}

/// Configuration for endpoints associated with a host.
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct EndpointsConfig {
    /// jwt public key path for verifying jwt token.
    pub jwt_public_key: Option<PathBuf>,
    /// list of endpoints for the host.
    #[serde(with = "serde_with::rust::maps_duplicate_key_is_error")]
    pub endpoints: BTreeMap<EndpointPath, EndpointConfig>,
    /// alternative hostnames.
    #[serde(default)]
    pub alternative_hostnames: Vec<Host>,
}

/// Represents a path for an endpoint in the proxy configuration.
#[derive(Deserialize, PartialEq, Eq, PartialOrd, Ord, Clone, Debug)]
#[serde(try_from = "&str")]
pub struct EndpointPath(pub String);

impl Deref for EndpointPath {
    type Target = String;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl TryFrom<&str> for EndpointPath {
    type Error = &'static str;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        let Ok(uri) = Uri::try_from(value) else {
            return Err("invalid endpoint");
        };
        if uri.scheme().is_some() {
            return Err("endpoint should not contain scheme");
        }
        if uri.authority().is_some() {
            return Err("endpoint should not contain host");
        }
        if uri.query().is_some() {
            return Err("endpoint should not contain query");
        }
        let path = uri.path();
        if path.is_empty() {
            return Err("endpoint path should not be empty");
        }
        if path == "*" {
            return Err("endpoint path should not be `*`");
        }
        Ok(Self(path.to_string()))
    }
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
    /// The identifier of the backend as defined in the backends section.
    pub backend: String,
    /// Methods allowed.
    /// Empty list means all methods are allowed.
    /// Example: ["GET", "POST"].
    pub methods_allowed: HashSet<Method>,
    /// Alternative paths to the endpoint.
    /// Useful for dealing with trailing slash.
    #[serde(default)]
    pub alternative_paths: Vec<EndpointPath>,
    /// Rate limit for the endpoint in requests per second by ip.
    /// You may want to raise this higher for private APIs.
    /// Note that this sums up all methods allowed.
    /// Default: 5.
    #[serde(default = "default_rate_limit")]
    pub ip_rate_limit_per_sec: Option<isize>,
    /// Rate limit for the endpoint in requests per second by user id.
    /// Note that this sums up all methods allowed.
    /// Default: 5.
    #[serde(default = "default_rate_limit")]
    pub user_id_rate_limit_per_sec: Option<isize>,
    /// Whether the endpoint is public and does not require authentication.
    /// Default: Some(AuthMethod::AuthHeader).
    #[serde(default = "default_auth")]
    pub auth: Option<AuthMethod>,
    /// Override the host level jwt public key.
    /// Default: None.
    #[serde(default)]
    pub jwt_public_key: Option<PathBuf>,
}

#[derive(Deserialize, Debug)]
#[serde(try_from = "&str")]
pub struct SocketAddrConfig(pub SocketAddr);

impl Deref for SocketAddrConfig {
    type Target = SocketAddr;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl TryFrom<&str> for SocketAddrConfig {
    type Error = String;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        let inner = if value.starts_with("unix:") {
            // format unix:/tmp/server.socket
            let path = value.trim_start_matches("unix:");
            let uds_socket = std::os::unix::net::SocketAddr::from_pathname(path)
                .map_err(|e| format!("invalid unix socket path: {e}"))?;
            SocketAddr::Unix(uds_socket)
        } else {
            let addr = std::net::SocketAddr::from_str(value)
                .map_err(|e| format!("invalid socket address: {e}"))?;
            SocketAddr::Inet(addr)
        };

        Ok(SocketAddrConfig(inner))
    }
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

#[cfg(test)]
mod config_tests {
    use super::*;

    #[test]
    fn test_endpoint_empty() {
        assert!(EndpointPath::try_from("").is_err());
    }

    #[test]
    fn test_endpoint_root_path() {
        assert!(&*EndpointPath::try_from("/").unwrap() == "/");
    }

    #[test]
    fn test_endpoint_empty_path() {
        assert!(Uri::try_from("www.baidu.com").unwrap().path().is_empty())
    }

    #[test]
    fn test_endpoint_with_host_and_path() {
        // does not support this format
        assert!(Uri::try_from("www.baidu.com/query").is_err())
    }

    #[test]
    fn test_endpoint_with_schema_path() {
        assert!(Uri::try_from("https://www.baidu.com").unwrap().path() == "/")
    }

    #[test]
    fn test_endpoint_with_path() {
        assert!(Uri::try_from("/auth?ok").unwrap().path() == "/auth")
    }
}
