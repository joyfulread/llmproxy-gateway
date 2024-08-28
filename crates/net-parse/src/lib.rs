use hyper::Uri;
use serde::{Deserialize, Deserializer};
use std::{
    fmt::{Display, Write},
    ops::Deref,
    str::FromStr as _,
};

pub const LLMPROXY_GATEWAY_IP: &str = "LLMProxy-Gateway-IP";

pub fn deserialize_uri<'de, D>(deserializer: D) -> Result<Uri, D::Error>
where
    D: Deserializer<'de>,
{
    let buf = String::deserialize(deserializer)?;

    Uri::from_maybe_shared(buf)
        .map_err(|e| serde::de::Error::custom(format!("error parsing uri {e}")))
}

pub fn deserialize_uri_option<'de, D>(deserializer: D) -> Result<Option<Uri>, D::Error>
where
    D: Deserializer<'de>,
{
    let buf = String::deserialize(deserializer)?;

    let uri = Uri::from_maybe_shared(buf)
        .map_err(|e| serde::de::Error::custom(format!("error parsing uri {e}")))?;
    Ok(Some(uri))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(try_from = "&str")]
pub enum SocketAddr {
    Inet(std::net::SocketAddr),
    Unix(std::os::unix::net::SocketAddr),
}

impl TryFrom<&str> for SocketAddr {
    type Error = String;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        const UNIX_PREFIX: &str = "unix:";
        if let Some(path) = value.strip_prefix(UNIX_PREFIX) {
            // format unix:/tmp/server.socket
            let uds_socket = std::os::unix::net::SocketAddr::from_pathname(path)
                .map_err(|e| format!("error parsing uds path: {e}"))?;
            Ok(SocketAddr::Unix(uds_socket))
        } else {
            let addr = std::net::SocketAddr::from_str(value)
                .map_err(|e| format!("error parsing socket address: {e}"))?;
            Ok(SocketAddr::Inet(addr))
        }
    }
}

/// Represents a host in the proxy configuration.
#[derive(Deserialize, PartialEq, Clone, Hash, Eq, PartialOrd, Ord, Debug)]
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

#[derive(Deserialize, PartialEq, Hash, Eq, PartialOrd, Ord, Clone, Debug)]
#[serde(try_from = "&str")]
pub enum EndpointMatch {
    Full(String),
    /// We ensure that this String always ends with `/`
    StartsWith(String),
}

impl Deref for EndpointMatch {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        match self {
            EndpointMatch::Full(s) => s,
            EndpointMatch::StartsWith(s) => s,
        }
    }
}

impl Display for EndpointMatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self)?;
        if let EndpointMatch::StartsWith(_) = self {
            f.write_char('*')?;
        }
        Ok(())
    }
}

impl TryFrom<&str> for EndpointMatch {
    type Error = &'static str;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        if let Some(value) = value.strip_suffix('*') {
            if value.ends_with('/') {
                Ok(EndpointMatch::StartsWith(EndpointPath::try_from(value)?.0))
            } else {
                Ok(EndpointMatch::StartsWith(
                    EndpointPath::try_from(format!("{}/", value).as_str())?.0,
                ))
            }
        } else {
            Ok(EndpointMatch::Full(EndpointPath::try_from(value)?.0))
        }
    }
}

impl EndpointMatch {
    /// Returns the tail of a path (with the prefix removed).
    /// So, `Some("")` for full match.
    pub fn matches<'a>(&self, path: &'a str) -> Option<&'a str> {
        match self {
            EndpointMatch::Full(s) => {
                if s == path {
                    Some("")
                } else {
                    None
                }
            }
            EndpointMatch::StartsWith(s) => path.strip_prefix(s),
        }
    }
}

/// Represents a path for an endpoint in the proxy configuration.
#[derive(Deserialize, PartialEq, Hash, Eq, PartialOrd, Ord, Clone, Debug)]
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

#[cfg(test)]
mod config_tests {
    use super::*;

    #[test]
    fn test_endpoint_empty() {
        assert!(EndpointPath::try_from("").is_err());
    }

    #[test]
    fn test_endpoint_match_star_match_all() {
        let em = EndpointMatch::try_from("*").unwrap();
        assert!(&*em == "/");
    }

    #[test]
    fn test_endpoint_match_star() {
        let em = EndpointMatch::try_from("/query/*").unwrap();
        assert!(&*em == "/query/");
        assert!(em.matches("/query/some/path").is_some());
        assert!(em.matches("/query").is_none());
        assert!(em.matches("/queryok").is_none());
    }

    #[test]
    fn test_endpoint_match_star2() {
        let em = EndpointMatch::try_from("/query*").unwrap();
        assert!(&*em == "/query/");
        assert!(em.matches("/query/some/path").is_some());
        assert!(em.matches("/query").is_none());
        assert!(em.matches("/queryok").is_none());
    }

    #[test]
    fn test_endpoint_root_path() {
        assert!(&*EndpointPath::try_from("/").unwrap() == "/");
    }

    #[test]
    fn test_endpoint_empty_path() {
        assert!(Uri::try_from("www.baidu.com:443")
            .unwrap()
            .path()
            .is_empty())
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
