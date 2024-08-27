use quic_proxy::{
    quic::server::init_server,
    server::{opts::CONF, run_proxy_server},
};

fn main() -> std::io::Result<()> {
    env_logger::init();

    let rt = tokio::init_runtime(CONF.workers).expect("failed to start runtime");

    rt.block_on(async {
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
