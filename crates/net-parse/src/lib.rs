use hyper::Uri;
use serde::{Deserialize, Deserializer};
use std::{ops::Deref, str::FromStr as _};

pub fn deserialize_uri<'de, D>(deserializer: D) -> Result<Uri, D::Error>
where
    D: Deserializer<'de>,
{
    let buf = String::deserialize(deserializer)?;

    Uri::from_maybe_shared(buf)
        .map_err(|e| serde::de::Error::custom(format!("error parsing uri {e}")))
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
