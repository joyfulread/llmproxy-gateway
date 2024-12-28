//! Main gateway logic here.
use crate::counters::*;
use crate::defaults::{DEFAULT_PEER_OPTIONS, ROBIN_ROUND_MAX_ITER};
use crate::proxy_config_file::AuthMethod;
use crate::proxy_service::{AuthSettings, EndPoint, EndPoints, Hosts};
use async_trait::async_trait;
use bytes::Bytes;
use cookie::Cookie;
use http::header::{self, COOKIE, HOST};
use http::{
    header::{AUTHORIZATION, STRICT_TRANSPORT_SECURITY},
    uri::{Parts, PathAndQuery},
    HeaderValue, StatusCode, Uri,
};
use net_parse::{EndpointMatch, LLMPROXY_GATEWAY_IP};
use pingora_core::protocols::http::error_resp::gen_error_response;
use pingora_core::{prelude::*, upstreams::peer::Scheme};
use pingora_http::{RequestHeader, ResponseHeader};
use pingora_limits::rate::Rate;
use pingora_load_balancing::{prelude::RoundRobin, LoadBalancer};
use pingora_proxy::{ProxyHttp, Session};
use std::{fmt::Debug, hash::Hash, str::FromStr as _, sync::Arc, time::Duration};

pub struct GateWay {
    pub hosts: Hosts,
    pub tls: bool,
}

pub struct RequestCtx {
    /// authentication information.
    claims: Option<String>,
    /// caching the load balancer.
    load_balancer: Option<Arc<LoadBalancer<RoundRobin>>>,
    /// whether should rewrite the path
    uri_rewrite: Option<Uri>,
    /// whether the request is barred by `request_filter`.
    filtered: bool,
    /// maximum body size limit before sending paylod too large error.
    body_size_limit: Option<usize>,
    /// read timeout.
    read_timeout: Option<Duration>,
    /// write timeout.
    write_timeout: Option<Duration>,
}

#[async_trait]
impl ProxyHttp for GateWay {
    type CTX = RequestCtx;
    fn new_ctx(&self) -> Self::CTX {
        RequestCtx {
            claims: None,
            load_balancer: None,
            uri_rewrite: None,
            filtered: false,
            body_size_limit: None,
            read_timeout: None,
            write_timeout: None,
        }
    }

    async fn request_filter(&self, session: &mut Session, ctx: &mut Self::CTX) -> Result<bool> {
        let endpoints = if session.is_http2() {
            let Some(host) = session.req_header().uri.host() else {
                return Self::reject(StatusCode::BAD_REQUEST, session, ctx).await;
            };
            let Some(endpoints) = self.hosts.get(host) else {
                return Self::reject(StatusCode::NOT_FOUND, session, ctx).await;
            };
            endpoints
        } else {
            let host_uri = session
                .get_header(HOST)
                .and_then(|value| value.to_str().ok())
                .and_then(|host_uri| Uri::from_str(host_uri).ok());
            let Some(host) = host_uri.as_ref().and_then(|uri| uri.host()) else {
                return Self::reject(StatusCode::BAD_REQUEST, session, ctx).await;
            };
            let Some(endpoints) = self.hosts.get(host) else {
                return Self::reject(StatusCode::NOT_FOUND, session, ctx).await;
            };
            endpoints
        };
        self.request_filter_inner(endpoints, session, ctx).await
    }

    async fn upstream_peer(
        &self,
        _session: &mut Session,
        ctx: &mut Self::CTX,
    ) -> Result<Box<HttpPeer>> {
        let Some(backend) = ctx
            .load_balancer
            .as_ref()
            .and_then(|lb| lb.select(&[], ROBIN_ROUND_MAX_ITER))
        else {
            return Err(Error::create(
                ErrorType::ConnectNoRoute,
                ErrorSource::Internal,
                Some("failed to select upstream peer".into()),
                None,
            ));
        };

        let mut options = DEFAULT_PEER_OPTIONS;
        options.read_timeout = ctx.read_timeout.take();
        options.write_timeout = ctx.write_timeout.take();

        let peer = Box::new(HttpPeer {
            _address: backend.addr,
            scheme: Scheme::HTTP,
            sni: String::new(),
            proxy: None,
            client_cert_key: None,
            group_key: 0,
            options,
        });
        Ok(peer)
    }

    async fn upstream_request_filter(
        &self,
        session: &mut Session,
        upstream_request: &mut RequestHeader,
        ctx: &mut Self::CTX,
    ) -> Result<()>
    where
        Self::CTX: Send + Sync,
    {
        if let Some(claims) = &ctx.claims {
            // authorized connections read userid from authorization headers
            upstream_request.insert_header(AUTHORIZATION, claims)?;
        }
        if let Some(ip) = session.client_addr() {
            upstream_request.insert_header(LLMPROXY_GATEWAY_IP, ip.to_string())?
        }
        if let Some(uri) = ctx.uri_rewrite.take() {
            upstream_request.set_uri(uri);
        }
        Ok(())
    }

    async fn request_body_filter(
        &self,
        session: &mut Session,
        _body: &mut Option<Bytes>,
        _end_of_stream: bool,
        ctx: &mut Self::CTX,
    ) -> Result<()>
    where
        Self::CTX: Send + Sync,
    {
        if ctx
            .body_size_limit
            .is_some_and(|limit| session.body_bytes_read() > limit)
        {
            ctx.filtered = true;
            let error = StatusCode::PAYLOAD_TOO_LARGE.as_u16();
            return Err(Error::new_down(ErrorType::HTTPStatus(error))
                .more_context("body payload too large"));
        }
        Ok(())
    }

    async fn response_filter(
        &self,
        _session: &mut Session,
        upstream_response: &mut ResponseHeader,
        _ctx: &mut Self::CTX,
    ) -> Result<()>
    where
        Self::CTX: Send + Sync,
    {
        const HSTS_STR: &str = "max-age=31536000; includeSubDomains; preload";
        const HSTS: HeaderValue = HeaderValue::from_static(HSTS_STR);

        if self.tls {
            upstream_response.insert_header(STRICT_TRANSPORT_SECURITY, HSTS)?;
        }
        Ok(())
    }

    fn suppress_error_log(&self, _session: &Session, _ctx: &Self::CTX, error: &Error) -> bool {
        match error.esource() {
            // suppress downstream error
            ErrorSource::Downstream => true,
            _ => false,
        }
    }

    async fn logging(
        &self,
        session: &mut Session,
        e: Option<&pingora_core::Error>,
        ctx: &mut Self::CTX,
    ) {
        let response_code = session
            .response_written()
            .map_or(StatusCode::PROCESSING, |resp| resp.status);

        // log error
        if let Some(e) = e {
            // skip error caused by body size limit.
            if response_code != StatusCode::PAYLOAD_TOO_LARGE {
                GATEWAY_ERROR_COUNT.inc();
                log::warn!(
                    "{} response code: {}, error: {}",
                    self.request_summary(session, ctx),
                    response_code.as_u16(),
                    e
                );
            }
        }

        GATEWAY_REQUESTS_TOTAL.inc();
        if ctx.filtered {
            // request rejected
            match response_code {
                StatusCode::BAD_REQUEST => GATEWAY_REQUESTS_BAD_REQUEST.inc(),
                StatusCode::NOT_FOUND => GATEWAY_REQUESTS_NOT_FOUND.inc(),
                StatusCode::METHOD_NOT_ALLOWED => GATEWAY_REQUESTS_METHOD_NOT_ALLOWED.inc(),
                StatusCode::TOO_MANY_REQUESTS => GATEWAY_REQUESTS_TOO_MANY_REQUESTS.inc(),
                StatusCode::UNAUTHORIZED => GATEWAY_REQUESTS_UNAUTHORIZED.inc(),
                StatusCode::PAYLOAD_TOO_LARGE => GATEWAY_REQUESTS_PAYLOAD_TOO_LARGE.inc(),
                _ => {}
            }
        } else {
            // request accepted
            if ctx.claims.is_some() {
                GATEWAY_REQUESTS_PRIVATE.inc();
            } else {
                GATEWAY_REQUESTS_PUBLIC.inc();
            }
            let protocal = if session.is_http2() {
                "HTTP/2"
            } else {
                "HTTP/1.x"
            };
            // log accepted requests
            log::info!(
                "{} {} response code: {}",
                protocal,
                self.request_summary(session, ctx),
                response_code.as_u16()
            );
        }
    }
}

impl GateWay {
    async fn request_filter_inner(
        &self,
        endpoints: &EndPoints,
        session: &mut Session,
        ctx: &mut RequestCtx,
    ) -> Result<bool> {
        let Some((endpoint, path_tail)) =
            match_endpoint(endpoints, session.req_header().uri.path())
        else {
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
            let Some(client_ip) = client_addrs.as_inet() else {
                // Unknown client ip
                return Self::reject(StatusCode::INTERNAL_SERVER_ERROR, session, ctx).await;
            };
            if !ip_rate_limiter.should_allow(&client_ip.ip()) {
                // Rate limit exceeded
                return Self::rate_limit_response(ip_rate_limiter.duration, session, ctx).await;
            }
        }

        // Authentication required
        if let AuthSettings::Private {
            rate,
            auth,
            jwt_public_key,
        } = &endpoint.auth
        {
            let Some(token) = (match auth {
                AuthMethod::Cookie { name } => Self::extract_cookie(name, session),
                AuthMethod::Query { name } => Self::process_query(name, session),
                AuthMethod::Bearer => Self::extract_bearer(session),
            }) else {
                // no authorization header
                return Self::reject(StatusCode::UNAUTHORIZED, session, ctx).await;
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
                    return Self::rate_limit_response(rate_limiter.duration, session, ctx).await;
                }
            }

            ctx.claims = Some(payload.to_string());
        }

        ctx.body_size_limit = endpoint.body_size_limit;
        ctx.load_balancer = Some(endpoint.load_balancer.clone());
        ctx.uri_rewrite =
            Self::rewrite_path(&session.req_header().uri, &endpoint.rewrite_to, path_tail);
        ctx.filtered = false;
        Ok(false)
    }

    /// Extract the bearer token from the header,
    /// and also strips the `bearer` prefix.
    fn extract_bearer(session: &Session) -> Option<&str> {
        session
            .get_header(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| {
                value.split_once(' ').and_then(|(auth_type, token)| {
                    const BEARER: &str = "Bearer";
                    if auth_type.eq_ignore_ascii_case(BEARER) {
                        Some(token)
                    } else {
                        None
                    }
                })
            })
    }

    /// Iterate and find the first cookie that matches `name`.
    fn extract_cookie<'a>(name: &str, session: &'a Session) -> Option<&'a str> {
        session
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
            })
    }

    /// This does several things.
    /// - Iterate through the query string and returns the first value of `name`.
    /// - Remove all pairs that have `name` as key.
    fn process_query<'a>(name: &str, session: &'a Session) -> Option<&'a str> {
        session
            .req_header()
            .uri
            .path_and_query()
            .and_then(|pq| pq.query())
            .and_then(|q| {
                q.split('&').find_map(|pair| {
                    let (q_name, value) = pair.split_once('=').unwrap_or((pair, ""));
                    if q_name == name {
                        // We expect the query string to have only one `name`-d secret.
                        Some(value)
                    } else {
                        None
                    }
                })
            })
    }

    async fn reject(code: StatusCode, session: &mut Session, ctx: &mut RequestCtx) -> Result<bool> {
        ctx.filtered = true;
        session.respond_error(code.as_u16()).await?;
        Ok(true)
    }

    async fn rate_limit_response(
        duration: u64,
        session: &mut Session,
        ctx: &mut RequestCtx,
    ) -> Result<bool> {
        ctx.filtered = true;
        let mut resp = gen_error_response(StatusCode::TOO_MANY_REQUESTS.as_u16());
        resp.insert_header(header::RETRY_AFTER, duration).ok();
        session
            .write_response_header(Box::new(resp), true)
            .await
            .unwrap_or_else(|e| {
                session.downstream_session.set_keepalive(None);
                log::error!("failed to send error response to downstream: {e}");
            });
        Ok(true)
    }

    fn rewrite_path(
        uri: &Uri,
        rewrite_path: &Option<EndpointMatch>,
        path_tail: &str,
    ) -> Option<Uri> {
        let Some(rewrite_path) = rewrite_path else {
            return None;
        };
        let mut new_url_parts = Parts::default();
        new_url_parts.scheme = uri.scheme().cloned();
        new_url_parts.authority = uri.authority().cloned();

        let query = uri.path_and_query().and_then(|p| p.query());
        let path_and_query = match (rewrite_path, query) {
            (EndpointMatch::Full(rewrite_path), Some(query)) => {
                format!("{rewrite_path}?{query}")
            }
            (EndpointMatch::StartsWith(path_start), Some(query)) => {
                format!("{path_start}{path_tail}?{query}")
            }
            (EndpointMatch::Full(rewrite_path), None) => rewrite_path.clone(),
            (EndpointMatch::StartsWith(path_start), None) => {
                format!("{path_start}{path_tail}")
            }
        };
        new_url_parts.path_and_query =
            PathAndQuery::from_maybe_shared(Bytes::from(path_and_query)).ok();

        let uri = Uri::from_parts(new_url_parts).unwrap_or_default();
        Some(uri)
    }
}

pub struct RateLimiter {
    rate: Rate,
    limit: isize,
    duration: u64,
}

impl RateLimiter {
    pub fn new(limit: isize, duration: u64) -> Self {
        Self {
            rate: Rate::new(Duration::from_secs(duration)),
            limit,
            duration,
        }
    }

    pub fn should_allow<T: Hash>(&self, key: &T) -> bool {
        self.rate.observe(key, 1) <= self.limit
    }
}

/// Extension trait for Vec to facilitate linear search for a key.
/// For cases where we have fewer than 100 keys,
/// linear search performs significantly faster than maps.
trait VecGet<V> {
    fn get(&self, k: &str) -> Option<&V>;
}

impl<V> VecGet<V> for Box<[(String, V)]> {
    fn get(&self, key: &str) -> Option<&V> {
        self.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
}

/// Returns endpoint found and path tail (for starts-with match).
fn match_endpoint<'a, 'b>(
    endpoints: &'a EndPoints,
    path: &'b str,
) -> Option<(&'a EndPoint, &'b str)> {
    endpoints
        .iter()
        .find_map(|(matcher, endpoint)| matcher.matches(path).map(|tail| (endpoint, tail)))
}

impl Debug for RateLimiter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RateLimiter")
            .field("limit", &self.limit)
            .finish()
    }
}
