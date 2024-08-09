pub(crate) mod counters;
pub(crate) mod defaults;
pub mod opt;
pub(crate) mod proxy_config_file;
pub mod proxy_service;

use async_trait::async_trait;
use counters::*;
use defaults::{DEFAULT_PEER_OPTIONS, ROBIN_ROUND_MAX_ITER};
use http::{
    header::{AUTHORIZATION, STRICT_TRANSPORT_SECURITY},
    uri::{Parts, PathAndQuery},
    HeaderValue, StatusCode, Uri,
};
pub use pingora_core::protocols::l4::socket::SocketAddr;
use pingora_core::{prelude::*, upstreams::peer::Scheme};
use pingora_http::{RequestHeader, ResponseHeader};
use pingora_load_balancing::{prelude::RoundRobin, LoadBalancer};
use pingora_proxy::{ProxyHttp, Session};
use proxy_service::Hosts;
use std::sync::Arc;

const HSTS_STR: &str = "max-age=31536000; includeSubDomains; preload";
const HSTS: HeaderValue = HeaderValue::from_static(HSTS_STR);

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
    path_rewrite: Option<Uri>,
    /// query string rewrite.
    query_rewrite: Option<String>,
    /// whether the request is barred by `request_filter`.
    filtered: bool,
}

#[async_trait]
impl ProxyHttp for GateWay {
    type CTX = RequestCtx;
    fn new_ctx(&self) -> Self::CTX {
        RequestCtx {
            claims: None,
            load_balancer: None,
            path_rewrite: None,
            query_rewrite: None,
            filtered: false,
        }
    }

    async fn request_filter(&self, session: &mut Session, ctx: &mut Self::CTX) -> Result<bool> {
        self.hosts.filter_request(session, ctx).await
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

        let peer = Box::new(HttpPeer {
            _address: backend.addr,
            scheme: Scheme::HTTP,
            sni: String::new(),
            proxy: None,
            client_cert_key: None,
            group_key: 0,
            options: DEFAULT_PEER_OPTIONS,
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
        if ctx.path_rewrite.is_none() && ctx.query_rewrite.is_none() {
            return Ok(());
        } /* else rewrite url */
        let mut new_url_parts = Parts::default();
        new_url_parts.scheme = upstream_request.uri.scheme().cloned();
        new_url_parts.authority = upstream_request.uri.authority().cloned();
        let path = match &ctx.path_rewrite {
            Some(rewrite_path) => rewrite_path.path(),
            None => upstream_request.uri.path(),
        };
        let query = match &ctx.query_rewrite {
            Some(rewrite_query) => Some(rewrite_query.as_str()),
            None => upstream_request
                .uri
                .path_and_query()
                .and_then(|p| p.query()),
        };
        let path_and_query = match query {
            Some(qeury) => {
                if qeury.is_empty() {
                    path.to_string()
                } else {
                    format!("{}?{}", path, qeury)
                }
            }
            None => path.to_string(),
        };
        new_url_parts.path_and_query = PathAndQuery::from_maybe_shared(path_and_query).ok();
        let uri = Uri::from_parts(new_url_parts).unwrap_or_default();
        upstream_request.set_uri(uri.clone());
        session.req_header_mut().set_uri(uri); // change this for removing credential from logging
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
            GATEWAY_ERROR_COUNT.inc();
            log::warn!(
                "{} response code: {}, error: {}",
                self.request_summary(session, ctx),
                response_code.as_u16(),
                e
            );
        }

        GATEWAY_REQUESTS_TOTAL.inc();
        if ctx.filtered {
            // request rejected
            match response_code {
                StatusCode::BAD_REQUEST => GATEWAY_REQUESTS_BAD_REQUEST.inc(),
                StatusCode::NOT_FOUND => GATEWAY_REQUESTS_NOT_FOUND.inc(),
                StatusCode::METHOD_NOT_ALLOWED => GATEWAY_REQUESTS_METHOD_NOT_ALLOWED.inc(),
                StatusCode::SERVICE_UNAVAILABLE => GATEWAY_REQUESTS_SERVICE_UNAVAILABLE.inc(),
                StatusCode::UNAUTHORIZED => GATEWAY_REQUESTS_UNAUTHORIZED.inc(),
                StatusCode::INTERNAL_SERVER_ERROR => {}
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
