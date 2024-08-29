pub mod opts;

use std::{io, sync::LazyLock, time::Duration};

use axum::{
    extract::State,
    response::{IntoResponse, Response},
    routing::post,
    Json,
};
use clap::Parser as _;
use email_service::Mail;
use h2c_server::{run_server_h2c, ServerConfig};
use hyper::StatusCode;
use lettre::{
    message::header::ContentType,
    transport::smtp::{
        client::{Tls, TlsParameters},
        PoolConfig, SMTP_PORT,
    },
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
};
use opts::{Config, Opts};

pub static CONF: LazyLock<Config> = LazyLock::new(|| {
    let opts = Opts::parse();
    let conf_file = std::fs::read(opts.config_file).unwrap();
    serde_yml::from_slice(&conf_file).unwrap()
});

pub type TokioMailer = AsyncSmtpTransport<Tokio1Executor>;
const DEFAULT_MIN_IDLE: u32 = 1;
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);

fn main() -> io::Result<()> {
    env_logger::init();

    // init runtime
    let rt = tokio::init_runtime(CONF.workers).expect("failed to start runtime");

    rt.block_on(async {
        let transport = TokioMailer::starttls_relay(CONF.outgoing_server.host().unwrap())
            .unwrap()
            .tls(Tls::Required(
                TlsParameters::builder(CONF.outgoing_server.host().unwrap().into())
                    .dangerous_accept_invalid_hostnames(true)
                    .build()
                    .unwrap(),
            ))
            .port(CONF.outgoing_server.port_u16().unwrap_or(SMTP_PORT))
            .pool_config(PoolConfig::default().min_idle(DEFAULT_MIN_IDLE))
            .timeout(Some(DEFAULT_TIMEOUT))
            .build();

        let app = axum::Router::new()
            .route("/send_email", post(send_email))
            .with_state(transport);

        run_server_h2c(&app, &CONF.bind, ServerConfig::default()).await
    })
}

async fn send_email(State(mailer): State<TokioMailer>, Json(mail): Json<Mail>) -> Response {
    let message = match Message::builder()
        .from(mail.from)
        .to(mail.to.clone())
        .header(ContentType::TEXT_HTML)
        .subject(mail.subject.clone())
        .body(mail.body)
    {
        Ok(message) => message,
        Err(e) => {
            let error_message = format!("error building mail message {e}");
            log::error!("{}", error_message);
            return (StatusCode::UNPROCESSABLE_ENTITY, error_message).into_response();
        }
    };
    if let Err(e) = mailer.send(message).await {
        let error_message = format!("error sending mail message {e}");
        log::error!("{}", error_message);
        return (StatusCode::INTERNAL_SERVER_ERROR, error_message).into_response();
    }
    log::info!("successfully sent `{}` mail to `{}`", mail.subject, mail.to);
    StatusCode::OK.into_response()
}
