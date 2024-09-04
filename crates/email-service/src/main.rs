pub mod exchange_oauth;
pub mod opts;

use std::{
    io,
    sync::{Arc, LazyLock, Mutex},
    time::Duration,
};

use axum::{
    extract::State,
    response::{IntoResponse, Response},
    routing::post,
    Json,
};
use clap::Parser as _;
use email_service::Mail;
use exchange_oauth::{access_token_provider, mailer_from_access_token};
use h2c_server::{run_server_h2c, ServerConfig};
use hyper::StatusCode;
use lettre::{
    message::header::ContentType, transport::smtp::AsyncSmtpTransportBuilder, AsyncSmtpTransport,
    AsyncTransport as _, Message, Tokio1Executor,
};
use opts::{Config, ExchangeOAuth, Opts};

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

pub type TokioMailer = AsyncSmtpTransport<Tokio1Executor>;
const DEFAULT_MIN_IDLE: u32 = 1;
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);

fn main() -> io::Result<()> {
    env_logger::init();

    // init runtime
    let rt = tokio::init_runtime(CONF.workers).expect("failed to start runtime");

    rt.block_on(async {
        // access token
        log::info!("obtaining exchange access token");
        let mut access_token = access_token_provider(EXCHANGE_SECRET.clone()).await?;

        // mailer
        let mailer = Arc::new(Mutex::new(mailer_from_access_token(
            EXCHANGE_SECRET.user.clone(),
            access_token.borrow_and_update().clone(),
        )));

        // update mailer client when access token gets refreshed.
        {
            let mailer_rx = mailer.clone();
            tokio::spawn(async move {
                loop {
                    if access_token.changed().await.is_err() {
                        break;
                    }
                    log::info!("succesfully updated access token");
                    let mailer = mailer_from_access_token(
                        EXCHANGE_SECRET.user.clone(),
                        access_token.borrow_and_update().clone(),
                    );
                    *mailer_rx.lock().unwrap() = mailer;
                }
            });
        }

        let app = axum::Router::new()
            .route("/send_email", post(send_email))
            .with_state(mailer);

        run_server_h2c(&app, &CONF.bind, ServerConfig::default()).await
    })
}

async fn send_email(
    State(mailer): State<Arc<Mutex<TokioMailer>>>,
    Json(mail): Json<Mail>,
) -> Response {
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
    let mailer = mailer.lock().unwrap().clone();
    if let Err(e) = mailer.send(message).await {
        let error_message = format!("error sending mail message {e}");
        log::error!("{}", error_message);
        return (StatusCode::INTERNAL_SERVER_ERROR, error_message).into_response();
    }
    log::info!("successfully sent `{}` mail to `{}`", mail.subject, mail.to);
    StatusCode::OK.into_response()
}
