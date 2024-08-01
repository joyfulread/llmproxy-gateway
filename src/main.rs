mod counters;
mod defaults;
mod opt;
mod proxy_config_file;
mod proxy_service;
mod verify_jwt;

use async_trait::async_trait;
use clap::Parser;
use counters::*;
use http::{
    header::{ALT_SVC, AUTHORIZATION},
    StatusCode,
};
use opt::Opt;
use pingora_core::{prelude::*, server::Server, upstreams::peer::Scheme};
use pingora_http::{RequestHeader, ResponseHeader};
use pingora_proxy::{http_proxy_service, ProxyHttp, Session};
use proxy_service::{Hosts, OptionLoadBalancer, ProxyService};
use serde::Deserialize;

struct GateWay {
    hosts: Hosts,
}

#[derive(Deserialize, Hash)]
#[allow(dead_code)]
pub struct UserIdClaims {
    id: u64,
    exp: u64,
}

pub struct RequestCtx {
    /// authentication information.
    user_id: Option<UserIdClaims>,
    /// caching the load balancer.
    load_balancer: OptionLoadBalancer,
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
            upstream_request.insert_header(AUTHORIZATION, user_id.id)?;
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

        if let Some(e) = e {
            GATEWAY_ERROR_COUNT.inc();
            log::warn!(
                "{} response code: {}, error: {}",
                self.request_summary(session, ctx),
                response_code.as_u16(),
                e
            );
        } else {
            log::info!(
                "{} response code: {}",
                self.request_summary(session, ctx),
                response_code.as_u16()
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
                StatusCode::FORBIDDEN => GATEWAY_REQUESTS_FORBIDDEN.inc(),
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
        }
    }
}

// TODO: zero-down upgrade script
// TODO: tests

fn main() {
    // load configurations
    let opt = Opt::parse();
    let proxy_service = match ProxyService::load(&opt.proxy_conf) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Failed to load proxy_config: {}", e);
            return;
        }
    };

    // create server and bootstrap
    let mut server = match Server::new(opt) {
        Ok(server) => server,
        Err(e) => {
            eprintln!("Failed to create server: {}", e);
            return;
        }
    };
    server.bootstrap();

    // add auxiliary services: health check, prometheus, sentry
    server.add_services(proxy_service.health_check_tasks);
    if let Some(prometheus) = proxy_service.prometheus {
        server.add_service(prometheus);
    }
    server.sentry = proxy_service.sentry;

    // add proxy services
    let mut proxy = http_proxy_service(
        &server.configuration,
        GateWay {
            hosts: proxy_service.hosts,
        },
    );
    match proxy_service.listen {
        proxy_service::Listen::NoTlsInet { addr } => proxy.add_tcp(&addr),
        proxy_service::Listen::NoTlsUnix { addr } => proxy.add_uds(&addr, None),
        proxy_service::Listen::Tls { addr, tls } => {
            proxy.add_tls_with_settings(&addr.to_string(), None, tls)
        }
    };
    server.add_service(proxy);

    // run
    server.run_forever();
}
