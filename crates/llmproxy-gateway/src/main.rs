use clap::Parser as _;
use gateway::opt::Opt;
use gateway::proxy_service::{self, ProxyService};
use gateway::GateWay;
use pingora_core::server::Server;
use pingora_proxy::http_proxy_service;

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
