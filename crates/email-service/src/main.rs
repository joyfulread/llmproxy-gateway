pub mod exchange;
pub mod handler;
pub mod opts;

use std::{io, sync::LazyLock, time::Duration};

use axum::routing::post;
use clap::Parser as _;
use endpoints::MAIL_SEND_EMAIL;
use exchange::create_mailer;
use h2c_server::{run_server_h2c, ServerConfig};
use handler::send_email;
use lettre::{transport::smtp::AsyncSmtpTransportBuilder, AsyncSmtpTransport, Tokio1Executor};
use opts::{Config, ExchangeOAuth, Opts};

pub type TokioMailer = AsyncSmtpTransport<Tokio1Executor>;

pub static CONF: LazyLock<Config> = LazyLock::new(|| {
    let opts = Opts::parse();
    let conf_file = std::fs::read(opts.config_file).unwrap();
    serde_yml::from_slice(&conf_file).unwrap()
});
pub static MAILER_PROTO: LazyLock<AsyncSmtpTransportBuilder> = LazyLock::new(|| {
    let outgoing_server_host = CONF
        .outgoing_server
        .host()
        .expect("missing outgoing server host");
    let outgoing_server_port = CONF
        .outgoing_server
        .port_u16()
        .expect("missing outgoing server port");
    TokioMailer::starttls_relay(outgoing_server_host)
        .unwrap()
        .port(outgoing_server_port)
});
pub static EXCHANGE_SECRET: LazyLock<ExchangeOAuth> = LazyLock::new(|| {
    let cred_file = std::fs::read(&CONF.credentials).unwrap();
    serde_yml::from_slice(&cred_file).unwrap()
});

const DEFAULT_MIN_IDLE: u32 = 1;
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);

fn main() -> io::Result<()> {
    env_logger::init();

    // init runtime
    let rt = tokio::init_runtime(CONF.workers).expect("failed to start runtime");

    rt.block_on(async {
        let mailer = create_mailer(EXCHANGE_SECRET.clone())
            .await
            .expect("failed to init mailer");

        let app = axum::Router::new()
            .route(MAIL_SEND_EMAIL.path(), post(send_email))
            .with_state(mailer);

        run_server_h2c(&app, &CONF.bind, ServerConfig::default()).await
    })
}
