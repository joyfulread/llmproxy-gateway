//! Further validation of proxy configurations.
use crate::{
    defaults::DEFAULT_HEALTH_CHECK_FREQ,
    gateway::RateLimiter,
    proxy_config_file::{
        AuthMethod, BackEndGroup, EndpointConfig, EndpointsConfig, ListenConfig, ProxyConfigFile,
    },
};
use auth::DecodingKey;
use http::{Extensions, Method, Uri};
use net_parse::{EndpointPath, Host, SocketAddr};
use pingora_core::{
    apps::prometheus_http_app::PrometheusServer,
    listeners::TlsSettings,
    prelude::*,
    protocols::l4,
    services::{listening, Service},
};
use pingora_load_balancing::{
    discovery,
    prelude::{RoundRobin, TcpHealthCheck},
    Backend, Backends, LoadBalancer,
};
use std::{collections::BTreeMap, fmt::Debug, path::Path, str::FromStr, sync::Arc};

pub struct ProxyService {
    pub hosts: Hosts,
    pub listen: Listen,
    pub prometheus: Option<listening::Service<PrometheusServer>>,
    pub sentry: Option<String>,
    pub health_check_tasks: Vec<Box<dyn Service>>,
}

impl ProxyService {
    pub fn load<P: AsRef<Path>>(path: P) -> Result<Self, String> {
        ProxyConfigFile::load(path)?.try_into()
    }
}

pub enum Listen {
    NoTlsInet { addr: String, h2c: bool },
    NoTlsUnix { addr: String, h2c: bool },
    Tls { addr: String, tls: TlsSettings },
}

pub type Hosts = Vec<(String, Arc<EndPoints>)>;

impl TryFrom<ProxyConfigFile> for ProxyService {
    type Error = String;

    fn try_from(conf: ProxyConfigFile) -> Result<Self, Self::Error> {
        // parsing backend
        if conf.backends.is_empty() {
            return Err("No backend defined".into());
        }
        let mut health_check_tasks = Vec::with_capacity(conf.backends.len());
        let mut backends = BTreeMap::new();
        for (id, backend) in conf.backends {
            let (backend, health_check) = create_backend(backend)
                .map_err(|e| format!("error creating backend for {}: {}", id, e))?;
            if let Some(health_check) = health_check {
                health_check_tasks.push(health_check);
            }
            backends.insert(id, backend);
        }

        let hosts = {
            if conf.hosts.is_empty() {
                return Err("No hosts defined".into());
            }
            let mut hosts = BTreeMap::new();
            for (host, endpoints) in conf.hosts {
                let (endpoints, alt_names) =
                    create_endpoints(endpoints, &backends).map_err(|e| {
                        format!("Error parsing proxy config for host `{}`: {}", host.0, e)
                    })?;
                if hosts.insert(host.clone(), endpoints.clone()).is_some() {
                    return Err(format!("duplicate alternative hostname `{}`", host.0));
                }
                for alt in alt_names {
                    if hosts.insert(alt.0, endpoints.clone()).is_some() {
                        return Err(format!("duplicate alternative hostname `{}`", host.0));
                    }
                }
            }
            hosts.into_iter().collect()
        };

        let listen = conf.listen.try_into()?;
        let prometheus = conf.prometheus.map(|addr| {
            let mut service = listening::Service::prometheus_http_service();
            service.add_tcp(&addr.to_string());
            service
        });
        let sentry = conf.sentry.map(|s| s.0);
        Ok(Self {
            hosts,
            prometheus,
            sentry,
            listen,
            health_check_tasks,
        })
    }
}

pub struct EndPoints {
    pub jwt_public_key: Option<DecodingKey>,
    pub endpoints: Vec<(String, EndPoint)>,
}

#[derive(Clone)]
pub struct EndPoint {
    /// the endpoint path to look up
    pub endpoint_path: String,
    /// rewrite the request uri if any
    pub rewrite_to: Option<Uri>,
    pub load_balancer: Arc<LoadBalancer<RoundRobin>>,
    pub ip_rate_limiter: Option<Arc<RateLimiter>>,
    pub methods_allowed: Option<Vec<Method>>,
    pub auth: AuthSettings,
    /// override host jwt public key
    pub jwt_public_key: Option<DecodingKey>,
}

#[derive(Debug, Clone)]
pub enum AuthSettings {
    Private {
        rate: Option<Arc<RateLimiter>>,
        auth: AuthMethod,
    },
    Public,
}

fn create_endpoints(
    conf: EndpointsConfig,
    backends: &BTreeMap<String, Arc<LoadBalancer<RoundRobin>>>,
) -> Result<(Arc<EndPoints>, Vec<Host>), String> {
    let jwt_public_key = match conf.jwt_public_key {
        None => None,
        Some(path) => Some(auth::load_decoding_key(path)?),
    };
    let mut endpoints = BTreeMap::new();
    for (endpoint_path, endpoint_config) in conf.endpoints {
        let Some(load_balancer) = backends.get(&endpoint_config.backend) else {
            return Err(format!(
                "backend id `{}` not found is backends definition for endpoint {}",
                endpoint_config.backend, endpoint_path.0
            ));
        };
        let endpoint = create_endpoint(
            endpoint_path.clone(),
            endpoint_config,
            load_balancer.clone(),
        )
        .map_err(|e| format!("config error for endpoint `{}`: {}", endpoint_path.0, e))?;
        for alt in endpoint {
            if matches!(alt.auth, AuthSettings::Private { .. })
                && jwt_public_key.is_none()
                && alt.jwt_public_key.is_none()
            {
                return Err(format!(
                    "endpoint `{}` is private but jwt key is missing",
                    endpoint_path.0
                ));
            } else if matches!(alt.auth, AuthSettings::Public) && alt.jwt_public_key.is_some() {
                return Err(format!(
                    "endpoint `{}` is public but jwt key is provided",
                    endpoint_path.0
                ));
            }
            if endpoints
                .insert(alt.endpoint_path.clone(), alt.clone())
                .is_some()
            {
                return Err(format!("duplicate endpoint path `{}`", endpoint_path.0));
            }
        }
    }
    let endpoints = endpoints.into_iter().collect();
    Ok((
        Arc::new(EndPoints {
            jwt_public_key,
            endpoints,
        }),
        conf.alternative_hostnames,
    ))
}

fn create_endpoint(
    endpoint_path: EndpointPath,
    conf: EndpointConfig,
    load_balancer: Arc<LoadBalancer<RoundRobin>>,
) -> Result<Vec<EndPoint>, String> {
    let ip_rate_limiter = create_rate_limiter(conf.ip_rate_limit_per_sec)?;

    let methods_allowed = if conf.methods_allowed.is_empty() {
        None
    } else {
        Some(conf.methods_allowed.into_iter().map(|m| m.0).collect())
    };

    let auth = match conf.auth {
        None => AuthSettings::Public,
        Some(auth) => AuthSettings::Private {
            rate: create_rate_limiter(conf.user_id_rate_limit_per_sec)?,
            auth,
        },
    };

    let jwt_public_key = match conf.jwt_public_key {
        None => None,
        Some(path) => Some(auth::load_decoding_key(path)?),
    };

    let mut endpoints = Vec::with_capacity(1 + conf.alternative_paths.len());
    endpoints.push(EndPoint {
        endpoint_path: endpoint_path.0.clone(),
        load_balancer: load_balancer.clone(),
        ip_rate_limiter: ip_rate_limiter.clone(),
        methods_allowed: methods_allowed.clone(),
        auth: auth.clone(),
        rewrite_to: None,
        jwt_public_key: jwt_public_key.clone(),
    });

    // prepare alternative paths
    let canonical = Uri::from_str(&endpoint_path).ok();
    for alt in conf.alternative_paths {
        endpoints.push(EndPoint {
            endpoint_path: alt.0,
            load_balancer: load_balancer.clone(),
            ip_rate_limiter: ip_rate_limiter.clone(),
            methods_allowed: methods_allowed.clone(),
            auth: auth.clone(),
            rewrite_to: canonical.clone(),
            jwt_public_key: jwt_public_key.clone(),
        });
    }

    Ok(endpoints)
}

type OptionDynService = Option<Box<dyn Service>>;

fn create_backend(
    backend: BackEndGroup,
) -> Result<(Arc<LoadBalancer<RoundRobin>>, OptionDynService), &'static str> {
    match backend.up_streams.len() {
        0 => Err("no upstreams specified"),
        // We use static discovery. Updating upstreams requires restarting the server.
        _ => {
            let discovery = discovery::Static::new(
                backend
                    .up_streams
                    .into_iter()
                    .map(|up| Backend {
                        addr: match up.addr {
                            SocketAddr::Inet(addr) => l4::socket::SocketAddr::Inet(addr),
                            SocketAddr::Unix(addr) => l4::socket::SocketAddr::Unix(addr),
                        },
                        weight: up.weight.unwrap_or(1),
                        ext: Extensions::new(),
                    })
                    .collect(),
            );
            let mut lb = LoadBalancer::from_backends(Backends::new(discovery));
            lb.set_health_check(TcpHealthCheck::new());
            lb.health_check_frequency = DEFAULT_HEALTH_CHECK_FREQ;
            let hc = Box::new(background_service("health check", lb));
            Ok((hc.task(), Some(hc as Box<dyn Service>)))
        }
    }
}

fn create_rate_limiter(
    rate_per_src: Option<isize>,
) -> Result<Option<Arc<RateLimiter>>, &'static str> {
    let rate_limiter = match rate_per_src {
        Some(limit) => {
            if limit <= 0 {
                return Err("rate limit config should be positive");
            }
            Some(Arc::new(RateLimiter::new(limit)))
        }
        None => None,
    };
    Ok(rate_limiter)
}

impl TryFrom<ListenConfig> for Listen {
    type Error = String;

    fn try_from(conf: ListenConfig) -> Result<Self, Self::Error> {
        let listen = match conf {
            ListenConfig::NoTls { addr, h2c } => match addr {
                SocketAddr::Inet(addr) => Listen::NoTlsInet {
                    addr: addr.to_string(),
                    h2c,
                },
                SocketAddr::Unix(addr) => Listen::NoTlsUnix {
                    addr: addr
                        .as_pathname()
                        .map_or_else(|| Err("unix socket should be named".to_string()), Ok)?
                        .to_str()
                        .map_or_else(
                            || Err("failed to convert unix socket name to string".to_string()),
                            Ok,
                        )?
                        .to_string(),
                    h2c,
                },
            },
            ListenConfig::Tls {
                addr,
                enable_h2,
                cert_path,
                key_path,
            } => {
                let cert_path = cert_path
                    .to_str()
                    .map_or_else(|| Err("bad cert path".to_string()), Ok)?;
                let key_path = key_path
                    .to_str()
                    .map_or_else(|| Err("bad key path".to_string()), Ok)?;
                let mut tls = TlsSettings::intermediate(cert_path, key_path).map_err(|e| {
                    format!(
                        "Error loading tls settings (cert_path: {cert_path}, key_path: {key_path}): {e}"
                    )
                })?;
                if enable_h2 {
                    tls.enable_h2();
                }
                let addr = addr.to_string();
                Listen::Tls { addr, tls }
            }
        };
        Ok(listen)
    }
}

impl Debug for EndPoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EndPoint")
            .field("endpoint_path", &self.endpoint_path)
            .field("ip_rate_limiter", &self.ip_rate_limiter)
            .field("methods_allowed", &self.methods_allowed)
            .field("auth", &self.auth)
            .field("rewrite_to", &self.rewrite_to)
            .finish()
    }
}

impl Debug for ProxyService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProxyService")
            .field("hosts", &self.hosts)
            .field("listen", &self.listen)
            .field("prometheus", &self.prometheus.is_some())
            .field("sentry", &self.sentry)
            .field("health_check_tasks", &self.health_check_tasks.len())
            .finish()
    }
}

impl Debug for Listen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let struct_name = match self {
            Listen::NoTlsInet { .. } => "NoTlsInet",
            Listen::NoTlsUnix { .. } => "NoTlsUnix",
            Listen::Tls { .. } => "Tls",
        };
        f.debug_struct(struct_name)
            .field(
                "addr",
                &match self {
                    Listen::NoTlsInet { addr, .. } => addr,
                    Listen::NoTlsUnix { addr, .. } => addr,
                    Listen::Tls { addr, .. } => addr,
                },
            )
            .finish()
    }
}

impl Debug for EndPoints {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EndPoints")
            .field("jwt_public_key", &self.jwt_public_key.is_some())
            .field("endpoints", &self.endpoints)
            .finish()
    }
}
