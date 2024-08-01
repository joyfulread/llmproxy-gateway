use crate::defaults::DEFAULT_RATE_LIMIT;
use http::{uri::Scheme, Uri};
use pingora_core::protocols::l4::socket::SocketAddr;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    str::FromStr,
};

/// Configuration for proxy settings, including host mappings and endpoint definitions.
#[derive(Deserialize)]
pub struct ProxyConfigFile {
    pub hosts: BTreeMap<Host, EndpointsConfig>,
    pub listen: ListenConfig,
    pub prometheus: Option<std::net::SocketAddr>,
    pub sentry: Option<SentryUri>,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub enum ListenConfig {
    NoTls {
        addr: SocketAddrConfig,
    },
    Tls {
        addr: std::net::SocketAddr,
        cert_path: PathBuf,
        key_path: PathBuf,
    },
}

#[derive(Deserialize)]
#[serde(try_from = "&[u8]")]
pub struct SentryUri(pub String);

impl TryFrom<&[u8]> for SentryUri {
    type Error = &'static str;

    fn try_from(value: &[u8]) -> Result<Self, Self::Error> {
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
        let config_file_str = std::fs::read_to_string(&path).map_err(|e| {
            format!(
                "error reading proxy config `{}`: {}",
                path.as_ref().display(),
                e
            )
        })?;
        toml::from_str(&config_file_str).map_err(|e| {
            format!(
                "error parsing proxy config `{}`: {}",
                path.as_ref().display(),
                e
            )
        })
    }
}

/// Represents a host in the proxy configuration.
#[derive(Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(try_from = "&[u8]")]
pub struct Host(pub String);

impl TryFrom<&[u8]> for Host {
    type Error = &'static str;

    fn try_from(value: &[u8]) -> Result<Self, Self::Error> {
        let Ok(uri) = Uri::try_from(value) else {
            return Err("invalid endpoint");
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
#[derive(Deserialize)]
pub struct EndpointsConfig {
    pub jwt_private_key: Option<PathBuf>,
    pub endpoints: BTreeMap<EndpointPath, EndpointConfig>,
}

/// Represents a path for an endpoint in the proxy configuration.
#[derive(Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(try_from = "&[u8]")]
pub struct EndpointPath(pub String);

impl TryFrom<&[u8]> for EndpointPath {
    type Error = &'static str;

    fn try_from(value: &[u8]) -> Result<Self, Self::Error> {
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

/// Configuration for individual endpoint, including load balancing and rate limits.
#[derive(Deserialize)]
pub struct EndpointConfig {
    /// Enable load balancing if there are multiple upstreams.
    /// This allows both tcp socksts and unix sockets.
    /// Example: unix:/tmp/server.socket, /tmp/server2.socket, 127.0.0.1:8080.
    pub up_streams: Vec<SocketAddrConfig>,
    /// Health check endpoint for the upstreams.
    /// Default: None.
    pub health_check: Option<EndpointPath>,
    /// Methods allowed. Omits the field if all methods are allowed.
    /// Default: None.
    #[serde(default = "default_method")]
    pub methods_allowed: Option<HashSet<Method>>,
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
    /// Default: false.
    #[serde(default = "default_is_public")]
    pub is_public: bool,
}

#[derive(Deserialize)]
#[serde(try_from = "&str")]
pub struct SocketAddrConfig(pub SocketAddr);

impl TryFrom<&str> for SocketAddrConfig {
    type Error = &'static str;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        let inner = SocketAddr::from_str(value).map_err(|_| "invalid socket/uds address")?;
        Ok(SocketAddrConfig(inner))
    }
}

#[derive(Deserialize, Hash, PartialEq, Eq)]
#[serde(try_from = "&[u8]")]
pub struct Method(pub http::Method);

impl TryFrom<&[u8]> for Method {
    type Error = &'static str;

    fn try_from(value: &[u8]) -> Result<Self, Self::Error> {
        let inner = http::Method::from_bytes(value).map_err(|_| "invalid method")?;
        Ok(Method(inner))
    }
}

fn default_method() -> Option<HashSet<Method>> {
    None
}

fn default_rate_limit() -> Option<isize> {
    DEFAULT_RATE_LIMIT
}

fn default_is_public() -> bool {
    false
}

#[cfg(test)]
mod config_tests {
    use super::*;

    #[test]
    fn test_endpoint_root_path() {
        assert!(EndpointPath::try_from(&b"/"[..]).unwrap().0 == "/");
    }

    #[test]
    fn test_endpoint_empty_path() {
        assert!(Uri::try_from("www.baidu.com").unwrap().path().is_empty())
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
