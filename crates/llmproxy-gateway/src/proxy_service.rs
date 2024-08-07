use crate::{
    defaults::{DEFAULT_HEALTH_CHECK_FREQ, HEALTHCHECK_HOST, ROBIN_ROUND_MAX_ITER},
    proxy_config_file::{
        AuthMethod, BackEndGroup, EndpointConfig, EndpointPath, EndpointsConfig, Host,
        ListenConfig, ProxyConfigFile,
    },
    RequestCtx,
};
use cookie::Cookie;
use http::{
    header::{AUTHORIZATION, COOKIE, HOST},
    Extensions, Method, StatusCode, Uri,
};
use jsonwebtoken::DecodingKey;
use pingora_core::{
    apps::prometheus_http_app::PrometheusServer,
    listeners::TlsSettings,
    prelude::*,
    protocols::l4::socket::SocketAddr,
    services::{listening, Service},
};
use pingora_http::RequestHeader;
use pingora_limits::rate::Rate;
use pingora_load_balancing::{
    discovery,
    health_check::{HealthCheck, HttpHealthCheck},
    prelude::{RoundRobin, TcpHealthCheck},
    Backend, Backends, LoadBalancer,
};
use pingora_proxy::Session;
use std::{
    collections::BTreeMap, fmt::Debug, hash::Hash, path::Path, str::FromStr, sync::Arc,
    time::Duration,
};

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

#[derive(Debug)]
pub struct Hosts(Vec<(String, Arc<EndPoints>)>);

impl Hosts {
    /// Returns true if exit, false if continue
    pub async fn filter_request(
        &self,
        session: &mut Session,
        ctx: &mut RequestCtx,
    ) -> Result<bool> {
        // get hosts from h2 / http1.1
        let host_uri = session
            .get_header(HOST)
            .and_then(|value| value.to_str().ok())
            .and_then(|host_uri| Uri::from_str(host_uri).ok());
        let option_host = if session.is_http2() {
            session.req_header().uri.host()
        } else {
            host_uri.as_ref().and_then(|host_uri| host_uri.host())
        };

        let Some(host) = option_host else {
            // HOST missing
            return Self::reject(StatusCode::BAD_REQUEST, session, ctx).await;
        };
        let Some(endpoints) = self.0.get(host) else {
            // Unknown HOST
            return Self::reject(StatusCode::NOT_FOUND, session, ctx).await;
        };
        let Some(endpoint) = endpoints.endpoints.get(session.req_header().uri.path()) else {
            // Unknown endpoint
            return Self::reject(StatusCode::NOT_FOUND, session, ctx).await;
        };
        if let Some(methods_allowed) = &endpoint.methods_allowed {
            if !methods_allowed.contains(&session.req_header().method) {
                // Method not allowed
                return Self::reject(StatusCode::METHOD_NOT_ALLOWED, session, ctx).await;
            }
        }

        // ip rate limiting
        if let Some(ip_rate_limiter) = &endpoint.ip_rate_limiter {
            let Some(client_addrs) = session.client_addr() else {
                // Unknown client address
                return Self::reject(StatusCode::INTERNAL_SERVER_ERROR, session, ctx).await;
            };
            if !ip_rate_limiter.should_allow(client_addrs) {
                // Rate limit exceeded
                return Self::reject(StatusCode::SERVICE_UNAVAILABLE, session, ctx).await;
            }
        }

        // Authentication required
        if let AuthSettings::Private { rate, auth } = &endpoint.auth {
            let Some(token) = (match auth {
                AuthMethod::Cookie { name } => session
                    .get_header(COOKIE)
                    .and_then(|value| value.to_str().ok())
                    .and_then(|value| {
                        Cookie::split_parse(value).find_map(|cookie| {
                            if cookie.as_ref().is_ok_and(|cookie| cookie.name() == name) {
                                cookie.ok().as_ref().and_then(Cookie::value_raw)
                            } else {
                                None
                            }
                        })
                    }),
                AuthMethod::Query { name } => session
                    .req_header()
                    .uri
                    .path_and_query()
                    .and_then(|pq| pq.query())
                    .and_then(|q| {
                        q.split('&').find_map(|pair| {
                            pair.split_once('=').and_then(|(q_name, value)| {
                                if q_name == name {
                                    Some(value)
                                } else {
                                    None
                                }
                            })
                        })
                    }),
                AuthMethod::Bearer => session
                    .get_header(AUTHORIZATION)
                    .and_then(|value| value.to_str().ok())
                    .and_then(|value| auth::extract_bearer_jwt(value)),
            }) else {
                // no authorization header
                return Self::reject(StatusCode::UNAUTHORIZED, session, ctx).await;
            };

            // prioritize endpoint key
            let Some(jwt_public_key) = endpoint
                .jwt_public_key
                .as_ref()
                .or(endpoints.jwt_public_key.as_ref())
            else {
                // JWT private key missing, this should never happen
                return Err(Error::create(
                    ErrorType::InternalError,
                    ErrorSource::Internal,
                    Some("missing jwt private key".into()),
                    None,
                ));
            };

            let Some((claims, payload)) =
                auth::decode_claims::<auth::Claims>(token, jwt_public_key)
            else {
                // invalid jwt
                return Self::reject(StatusCode::UNAUTHORIZED, session, ctx).await;
            };

            if let Some(rate_limiter) = rate {
                if !rate_limiter.should_allow(&claims.sub) {
                    // Rate limit exceeded
                    return Self::reject(StatusCode::SERVICE_UNAVAILABLE, session, ctx).await;
                }
            }

            ctx.claims = Some(payload.to_string());
        }

        ctx.load_balancer = endpoint.load_balancer.clone();
        ctx.rewrite_to = endpoint.rewrite_to.clone();
        ctx.filtered = false;
        Ok(false)
    }

    async fn reject(code: StatusCode, session: &mut Session, ctx: &mut RequestCtx) -> Result<bool> {
        session.respond_error(code.as_u16()).await.ok();
        ctx.filtered = true;
        Ok(true)
    }
}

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
                if hosts.insert(host.0.clone(), endpoints.clone()).is_some() {
                    return Err(format!("duplicate alternative hostname `{}`", host.0));
                }
                for alt in alt_names {
                    if hosts.insert(alt.0, endpoints.clone()).is_some() {
                        return Err(format!("duplicate alternative hostname `{}`", host.0));
                    }
                }
            }
            Hosts(hosts.into_iter().collect())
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
    pub load_balancer: OptionLoadBalancer,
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

#[derive(Clone)]
pub enum OptionLoadBalancer {
    Some(Arc<LoadBalancer<RoundRobin>>),
    None(Backend),
    Uninit,
}

impl OptionLoadBalancer {
    pub fn select(&self) -> Option<Backend> {
        match self {
            OptionLoadBalancer::Some(load_balancer) => {
                load_balancer.select(b"", ROBIN_ROUND_MAX_ITER)
            }
            OptionLoadBalancer::None(backend) => Some(backend.clone()),
            OptionLoadBalancer::Uninit => None,
        }
    }
}

pub struct RateLimiter {
    rate: Rate,
    limit: isize,
}

impl RateLimiter {
    /// throttle if rate limit of previous second is exceeded
    /// or if rate limit of current second is exceeded
    pub fn should_allow<T: Hash>(&self, key: &T) -> bool {
        self.rate.rate(key) <= self.limit as f64 && self.rate.observe(key, 1) <= self.limit
    }
}

fn create_endpoints(
    conf: EndpointsConfig,
    backends: &BTreeMap<String, OptionLoadBalancer>,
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
    load_balancer: OptionLoadBalancer,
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
    let canonical = Uri::from_str(&endpoint_path.0).ok();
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
    mut backend: BackEndGroup,
) -> Result<(OptionLoadBalancer, OptionDynService), &'static str> {
    match backend.up_streams.len() {
        0 => Err("no upstreams specified"),
        // No need for load balancing if there is only one upstream.
        1 => Ok((
            OptionLoadBalancer::None(Backend {
                // the unwrap is safe because we checked the length above
                addr: backend.up_streams.pop().unwrap().addr.0,
                weight: 1,
                ext: Extensions::new(),
            }),
            None,
        )),
        // We use static discovery. Updating upstreams requires restarting the server.
        _ => {
            let discovery = discovery::Static::new(
                backend
                    .up_streams
                    .into_iter()
                    .map(|up| Backend {
                        addr: up.addr.0,
                        weight: up.weight.unwrap_or(1),
                        ext: Extensions::new(),
                    })
                    .collect(),
            );
            let mut lb = LoadBalancer::from_backends(Backends::new(discovery));
            let hc = if let Some(endpoint) = backend.health_check {
                let mut hc = HttpHealthCheck::new(HEALTHCHECK_HOST, false);
                hc.req = RequestHeader::build("GET", endpoint.0.as_bytes(), None)
                    .map_err(|_| "failed to build request")?;
                Box::new(hc) as Box<dyn HealthCheck + Send + Sync + 'static>
            } else {
                TcpHealthCheck::new() as Box<dyn HealthCheck + Send + Sync + 'static>
            };
            lb.set_health_check(hc);
            lb.health_check_frequency = DEFAULT_HEALTH_CHECK_FREQ;
            let hc = Box::new(background_service("health check", lb));
            Ok((
                OptionLoadBalancer::Some(hc.task()),
                Some(hc as Box<dyn Service>),
            ))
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
            Some(Arc::new(RateLimiter {
                rate: Rate::new(Duration::from_secs(1)),
                limit,
            }))
        }
        None => None,
    };
    Ok(rate_limiter)
}

impl TryFrom<ListenConfig> for Listen {
    type Error = String;

    fn try_from(conf: ListenConfig) -> Result<Self, Self::Error> {
        let listen = match conf {
            ListenConfig::NoTls { addr, h2c } => match addr.0 {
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

/// Extension trait for Vec to facilitate linear search for a key.
/// For cases where we have fewer than 100 keys,
/// linear search performs significantly faster than maps.
trait VecGet<V> {
    fn get(&self, k: &str) -> Option<&V>;
}

impl<V> VecGet<V> for Vec<(String, V)> {
    fn get(&self, key: &str) -> Option<&V> {
        self.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
}

impl Debug for EndPoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EndPoint")
            .field("endpoint_path", &self.endpoint_path)
            .field("load_balancer", &self.load_balancer)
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

impl Debug for OptionLoadBalancer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OptionLoadBalancer::Some(_) => f.write_str("Some"),
            OptionLoadBalancer::None(backend) => f.debug_tuple("None").field(backend).finish(),
            OptionLoadBalancer::Uninit => f.write_str("Uninit"),
        }
    }
}

impl Debug for RateLimiter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RateLimiter")
            .field("limit", &self.limit)
            .finish()
    }
}
