use clap::Parser as _;
use gateway::{GateWay, Listen, Opt, ProxyServices};
use pingora_core::apps::HttpServerOptions;
use pingora_core::server::Server;
use pingora_proxy::http_proxy_service;

fn main() -> Result<(), String> {
    env_logger::Builder::from_default_env().init();

    // load configurations
    let opt = Opt::parse();
    let proxy_services = ProxyServices::load(&opt.proxy_conf)
        .map_err(|e| format!("Failed to load proxy_config: {}", e))?;

    // create server and bootstrap
    let mut server = Server::new(opt).map_err(|e| format!("Failed to create server: {}", e))?;
    server.sentry = proxy_services.sentry.map(|dsn| dsn.into());
    server.bootstrap();

    // add auxiliary services: health check, prometheus, sentry
    server.add_services(proxy_services.health_check_tasks);
    if let Some(prometheus) = proxy_services.prometheus {
        server.add_service(prometheus);
    }

    // add services
    for service in proxy_services.services {
        // add proxy services
        let mut proxy = http_proxy_service(
            &server.configuration,
            GateWay {
                hosts: service.hosts,
                tls: matches!(service.listen, Listen::Tls { .. }),
            },
        );

        // use h2c
        let mut enable_h2c = || {
            let app_logic = proxy.app_logic_mut().unwrap();
            let mut server_options = HttpServerOptions::default();
            server_options.h2c = true;
            app_logic.server_options = Some(server_options);
        };

        match service.listen {
            Listen::NoTlsInet { addr, h2c } => {
                if h2c {
                    enable_h2c();
                }
                proxy.add_tcp(&addr)
            }
            Listen::NoTlsUnix { addr, h2c } => {
                if h2c {
                    enable_h2c();
                }
                proxy.add_uds(&addr, None)
            }
            Listen::Tls { addr, tls } => proxy.add_tls_with_settings(&addr.to_string(), None, tls),
        };
        server.add_service(proxy);
    }

    // run
    server.run_forever();
}
