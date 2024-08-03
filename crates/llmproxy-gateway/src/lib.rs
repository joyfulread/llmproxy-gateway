pub(crate) mod counters;
pub(crate) mod defaults;
pub mod opt;
pub(crate) mod proxy_config_file;
pub mod proxy_service;

use async_trait::async_trait;
use auth::UserIdClaims;
use counters::*;
use http::{
    header::{ALT_SVC, AUTHORIZATION},
    StatusCode, Uri,
};
pub use pingora_core::protocols::l4::socket::SocketAddr;
use pingora_core::{prelude::*, upstreams::peer::Scheme};
use pingora_http::{RequestHeader, ResponseHeader};
use pingora_proxy::{ProxyHttp, Session};
pub use proxy_config_file::SocketAddrConfig;
use proxy_service::{Hosts, OptionLoadBalancer};

pub struct GateWay {
    pub hosts: Hosts,
}

pub struct RequestCtx {
    /// authentication information.
    user_id: Option<UserIdClaims>,
    /// caching the load balancer.
    load_balancer: OptionLoadBalancer,
    /// whether should rewrite the path
    rewrite_to: Option<Uri>,
    /// whether the request is barred by `request_filter`.
    filtered: bool,
}

#[async_trait]
impl ProxyHttp for GateWay {
    type CTX = RequestCtx;
    fn new_ctx(&self) -> Self::CTX {
        RequestCtx {
            user_id: None,
            load_balancer: OptionLoadBalancer::Uninit,
            rewrite_to: None,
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
        let Some(backend) = ctx.load_balancer.select() else {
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
            options: defaults::peer_options(),
        });
        Ok(peer)
    }

    async fn upstream_request_filter(
        &self,
        _session: &mut Session,
        upstream_request: &mut RequestHeader,
        ctx: &mut Self::CTX,
    ) -> Result<()>
    where
        Self::CTX: Send + Sync,
    {
        if let Some(user_id) = &ctx.user_id {
            // authorized connections read userid from authorization headers
            upstream_request.insert_header(AUTHORIZATION, user_id.sub)?;
        }
        if let Some(uri) = &ctx.rewrite_to {
            // rewrite uri as required
            upstream_request.set_uri(uri.clone());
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
        // because we don't support h3
        upstream_response.remove_header(&ALT_SVC);
        Ok(())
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
            if ctx.user_id.is_some() {
                GATEWAY_REQUESTS_PRIVATE.inc();
            } else {
                GATEWAY_REQUESTS_PUBLIC.inc();
            }
            // log accepted requests
            log::info!(
                "{} response code: {}",
                self.request_summary(session, ctx),
                response_code.as_u16()
            );
        }
    }
}
