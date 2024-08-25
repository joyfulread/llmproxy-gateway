use quic_proxy::{
    quic::server::init_server,
    server::{opts::CONF, run_proxy_server},
};

fn main() -> std::io::Result<()> {
    env_logger::init();

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(CONF.workers)
        .build()
        .expect("failed to build tokio runtime");

    runtime.block_on(async {
        run_proxy_server(
            init_server(CONF.bind, &CONF.key, &CONF.cert, &CONF.client_sni).await?,
            CONF.quic_connect_timeout,
            CONF.tcp_connect_timeout,
            CONF.grace_period,
            CONF.ns_resolve_config,
        )
        .await
    })
}
