//! Further validation of proxy configurations.
use crate::{
    defaults::DEFAULT_HEALTH_CHECK_FREQ,
    gateway::RateLimiter,
    proxy_config_file::{
        AuthMethod, BackEndGroup, EndpointConfig, EndpointsConfig, ListenConfig, ProxyConfigFile,
        RateLimitConfig, ServiceConfig,
    },
};
use auth::DecodingKey;
use http::{Extensions, Method};
use net_parse::{EndpointMatch, Host, SocketAddr};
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
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Debug,
    path::Path,
    sync::Arc,
    time::Duration,
};

pub struct ProxyServices {
    pub services: Vec<ProxyService>,
    pub health_check_tasks: Vec<Box<dyn Service>>,
    pub prometheus: Option<listening::Service<PrometheusServer>>,
    pub sentry: Option<String>,
}

pub struct ProxyService {
    pub hosts: Hosts,
    pub listen: Listen,
}

impl ProxyServices {
    pub fn load<P: AsRef<Path>>(path: P) -> Result<Self, String> {
        ProxyConfigFile::load(path)?.try_into()
    }
}

pub enum Listen {
    NoTlsInet { addr: String, h2c: bool },
    NoTlsUnix { addr: String, h2c: bool },
    Tls { addr: String, tls: TlsSettings },
}

impl Listen {
    pub fn addr(&self) -> &str {
        match self {
            Self::NoTlsInet { addr, .. }
            | Self::Tls { addr, .. }
            | Self::NoTlsUnix { addr, .. } => addr,
        }
    }
}

pub type Hosts = Box<[(String, Arc<EndPoints>)]>;

impl TryFrom<ProxyConfigFile> for ProxyServices {
    type Error = String;

    fn try_from(conf: ProxyConfigFile) -> Result<Self, Self::Error> {
        if conf.backends.is_empty() {
            return Err("No backend defined".into());
        }

        // parsing backend
        let mut backends = BTreeMap::new();
        let mut health_check_tasks = Vec::with_capacity(conf.backends.len());
        for (id, backend) in conf.backends {
            let (backend, health_check) = create_backend(backend)
                .map_err(|e| format!("error creating backend for {}: {}", id, e))?;
            if let Some(health_check) = health_check {
                health_check_tasks.push(health_check);
            }
            backends.insert(id, backend);
        }

        // parsing hosts
        let mut services = Vec::with_capacity(conf.services.len());
        let mut addr_checker = BTreeSet::new();
        for (name, service) in conf.services.into_iter() {
            let service = create_proxy_service(service, &backends)?;
            if !addr_checker.insert(service.listen.addr().to_string()) {
                return Err(format!(
                    "duplicate listen address `{}` for service {}",
                    service.listen.addr(),
                    name
                ));
            }
            services.push(service);
        }

        // parsing the rest of the sections.
        let prometheus = conf.prometheus.map(|addr| {
            let mut service = listening::Service::prometheus_http_service();
            service.add_tcp(&addr.to_string());
            service
        });
        let sentry = conf.sentry.map(|s| s.0);
        Ok(Self {
            services,
            prometheus,
            sentry,
            health_check_tasks,
        })
    }
}

fn create_proxy_service(
    conf: ServiceConfig,
    backends: &BTreeMap<String, Arc<LoadBalancer<RoundRobin>>>,
) -> Result<ProxyService, String> {
    if conf.hosts.is_empty() {
        return Err("No hosts defined".into());
    }

    // parsing listen
    let listen = conf.listen.try_into()?;
    let is_unix_domain = matches!(listen, Listen::NoTlsUnix { .. });

    // parsing hosts
    let mut hosts = BTreeMap::new();
    for (host, endpoints) in conf.hosts {
        let host_name = host.0.clone();
        let (endpoints, host_set) =
            create_endpoints_group(host, endpoints, backends, is_unix_domain).map_err(|e| {
                format!("Error parsing proxy config for host `{}`: {}", host_name, e)
            })?;
        for host in host_set {
            if hosts.insert(host.0, endpoints.clone()).is_some() {
                return Err(format!("duplicate alternative hostname `{}`", host_name));
            }
        }
    }
    let hosts = hosts.into_iter().collect();

    Ok(ProxyService { hosts, listen })
}

pub type EndPoints = Box<[(EndpointMatch, EndPoint)]>;

#[derive(Clone)]
pub struct EndPoint {
    pub rewrite_to: Option<EndpointMatch>, // rewrite the request uri to canonical form.
    pub load_balancer: Arc<LoadBalancer<RoundRobin>>,
    pub ip_rate_limiter: Option<Arc<RateLimiter>>,
    pub methods_allowed: Option<Vec<Method>>,
    pub auth: AuthSettings,
    pub body_size_limit: Option<usize>,
    pub read_timeout: Option<Duration>,
    pub write_timeout: Option<Duration>,
}

#[derive(Clone)]
pub enum AuthSettings {
    Private {
        rate: Option<Arc<RateLimiter>>,
        auth: AuthMethod,
        jwt_public_key: Arc<DecodingKey>,
    },
    Public,
}

/// Create the endpoints group that belongs to a common set
/// of host names.
///
/// Returns two items:
/// 1. mapping from endpoint paths to endpoint backends.
/// 2. a list of acceptable hosts for these endpoints.
fn create_endpoints_group(
    host: Host,
    mut conf: EndpointsConfig,
    backends: &BTreeMap<String, Arc<LoadBalancer<RoundRobin>>>,
    is_unix_domain: bool,
) -> Result<(Arc<EndPoints>, Vec<Host>), String> {
    let group_jwt_public_key = match conf.jwt_public_key {
        None => None,
        Some(path) => Some(Arc::new(auth::load_decoding_key(path)?)),
    };
    let mut endpoints = Vec::new();
    let mut path_dup_checker = BTreeSet::new();
    for endpoint in conf.endpoints {
        let endpoint_path_name = endpoint.path.to_string();
        let Some(load_balancer) = backends.get(&endpoint.backend) else {
            return Err(format!(
                "backend id `{}` not found in backends definition for endpoint {}",
                endpoint.backend, endpoint_path_name
            ));
        };

        let endpoint_alts = create_endpoint_alts(
            endpoint,
            load_balancer,
            &group_jwt_public_key,
            is_unix_domain,
        )
        .map_err(|e| format!("config error for endpoint `{}`: {}", endpoint_path_name, e))?;
        // update endpoints jwt settings.
        for (alt_path, endpoint) in endpoint_alts {
            if !path_dup_checker.insert(alt_path.clone()) {
                return Err(format!("duplicate endpoint path `{}`", endpoint_path_name));
            }
            endpoints.push((alt_path, endpoint));
        }
    }
    let mut hosts = Vec::with_capacity(conf.alternative_hostnames.len() + 1);
    hosts.push(host);
    hosts.append(&mut conf.alternative_hostnames);
    Ok((Arc::new(endpoints.into_boxed_slice()), hosts))
}

// Returns a mapping from lookup path to endpoint.
fn create_endpoint_alts(
    conf: EndpointConfig,
    load_balancer: &Arc<LoadBalancer<RoundRobin>>,
    group_jwt_public_key: &Option<Arc<DecodingKey>>,
    is_unix_domain: bool,
) -> Result<Vec<(EndpointMatch, EndPoint)>, String> {
    let ip_rate_limiter = create_rate_limiter(conf.ip_rate_limit)?;
    if is_unix_domain && ip_rate_limiter.is_some() {
        return Err(format!(
            "ip rate limiter is not supported for unix domain sockets: {}",
            conf.path
        ));
    }

    let methods_allowed = if conf.methods_allowed.is_empty() {
        None
    } else {
        Some(conf.methods_allowed.into_iter().map(|m| m.0).collect())
    };

    let jwt_public_key = match conf.jwt_public_key {
        None => None,
        Some(path) => Some(Arc::new(auth::load_decoding_key(path)?)),
    };

    let auth = match conf.auth {
        None => {
            if jwt_public_key.is_some() {
                return Err(format!(
                    "endpoint `{}` is public but endpoint jwt key is provided, double check!",
                    conf.path
                ));
            }
            AuthSettings::Public
        }
        Some(auth) => {
            // prioritizes endpoint jwt public key over group jwt public key
            let Some(jwt_public_key) = jwt_public_key.or_else(|| group_jwt_public_key.clone())
            else {
                return Err(format!(
                    "endpoint `{}` is private but jwt key is missing",
                    conf.path
                ));
            };
            AuthSettings::Private {
                rate: create_rate_limiter(conf.user_id_rate_limit)?,
                auth,
                jwt_public_key,
            }
        }
    };

    let rewrite_to = match (&conf.rewrite_path, &conf.path) {
        (Some(EndpointMatch::StartsWith(_)), EndpointMatch::StartsWith(_))
        | (Some(EndpointMatch::Full(_)), EndpointMatch::Full(_)) => conf.rewrite_path,
        (None, _) => None,
        (Some(EndpointMatch::StartsWith(_)), EndpointMatch::Full(_)) => {
            return Err("rewrite_path cannot be wildcard for non-wildcard endpoint".into());
        }
        (Some(EndpointMatch::Full(_)), EndpointMatch::StartsWith(_)) => {
            return Err("rewrite_path must be wildcard for wildcard endpoint".into());
        }
    };

    let mut endpoints = Vec::with_capacity(1 + conf.alternative_paths.len());
    endpoints.push((
        conf.path.clone(),
        EndPoint {
            load_balancer: load_balancer.clone(),
            ip_rate_limiter: ip_rate_limiter.clone(),
            methods_allowed: methods_allowed.clone(),
            auth: auth.clone(),
            rewrite_to: rewrite_to.clone(),
            body_size_limit: conf.body_size_limit,
            read_timeout: conf.read_timeout.map(Duration::from_secs),
            write_timeout: conf.write_timeout.map(Duration::from_secs),
        },
    ));

    if conf.alternative_paths.is_empty() {
        return Ok(endpoints);
    }

    // Now that there are some alternative_paths, and we do not allow wildcard.
    let EndpointMatch::Full(endpoint_path) = conf.path else {
        return Err("alternative paths not supported for match`*` endpoint".into());
    };

    // prepare alternative paths
    let endpoint_path = Some(EndpointMatch::Full(endpoint_path));
    for alt in conf.alternative_paths {
        endpoints.push((
            EndpointMatch::Full(alt.0),
            EndPoint {
                load_balancer: load_balancer.clone(),
                ip_rate_limiter: ip_rate_limiter.clone(),
                methods_allowed: methods_allowed.clone(),
                auth: auth.clone(),
                rewrite_to: rewrite_to.clone().or_else(|| endpoint_path.clone()),
                body_size_limit: conf.body_size_limit,
                read_timeout: conf.read_timeout.map(Duration::from_secs),
                write_timeout: conf.write_timeout.map(Duration::from_secs),
            },
        ));
    }

    Ok(endpoints)
}

type OptionDynService = Option<Box<dyn Service>>;

fn create_backend(
    backend: BackEndGroup,
) -> Result<(Arc<LoadBalancer<RoundRobin>>, OptionDynService), &'static str> {
    if backend.up_streams.is_empty() {
        return Err("no upstreams specified");
    }
    // We use static discovery. Updating upstreams requires restarting the server.
    let discovery = discovery::Static::new(
        backend
            .up_streams
            .into_iter()
            .map(|up| Backend {
                addr: match up.addr {
                    SocketAddr::Inet(addr) => l4::socket::SocketAddr::Inet(addr),
                    SocketAddr::Unix(addr) => l4::socket::SocketAddr::Unix(addr),
                },
                weight: up.weight,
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

fn create_rate_limiter(
    rate: Option<RateLimitConfig>,
) -> Result<Option<Arc<RateLimiter>>, &'static str> {
    let rate_limiter = match rate {
        Some(rate) => {
            if rate.limit <= 0 {
                return Err("rate limit config should be positive");
            }
            if rate.duration == 0 {
                return Err("rate limit duration should not be 0");
            }
            Some(Arc::new(RateLimiter::new(rate.limit, rate.duration)))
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
            .field("ip_rate_limiter", &self.ip_rate_limiter)
            .field("methods_allowed", &self.methods_allowed)
            .field("rewrite_to", &self.rewrite_to)
            .finish()
    }
}

impl Debug for ProxyServices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProxyService")
            .field("number of services", &self.services.len())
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

impl Debug for AuthSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuthSettings::Private { rate, auth, .. } => f
                .debug_struct("AuthSettings::Private")
                .field("rate", rate)
                .field("auth", auth)
                .finish(),
            AuthSettings::Public => f.write_str("AuthSettings::Public"),
        }
    }
}
