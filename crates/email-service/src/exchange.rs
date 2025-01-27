use std::{
    io,
    sync::{Arc, Mutex},
    time::Duration,
};

use crate::{
    opts::ExchangeOAuth, TokioMailer, DEFAULT_MIN_IDLE, DEFAULT_TIMEOUT, EXCHANGE_SECRET,
    MAILER_PROTO,
};
use lettre::transport::smtp::{
    authentication::{Credentials, Mechanism},
    PoolConfig,
};
use tokio::time::sleep;

const LOGIN_URL: &str = "https://login.microsoftonline.com/";
const RETRY_ACCESS_TOKEN: u64 = 5;
const SMTP_SCOPE: &str = "https://outlook.office365.com/.default";

pub async fn create_mailer(exchange_secret: ExchangeOAuth) -> io::Result<Arc<Mutex<TokioMailer>>> {
    log::info!("initializing exchange client");
    let oauth_client = create_oath_client(exchange_secret).await?;

    log::info!("obtaining exchange access token");
    let (access_token, expires_in) = request_access_token(&oauth_client).await?;

    let mailer = Arc::new(Mutex::new(mailer_from_access_token(
        EXCHANGE_SECRET.user.clone(),
        access_token,
    )));
    spawn_access_token_refresh_task(&mailer, oauth_client, expires_in);
    Ok(mailer)
}

fn spawn_access_token_refresh_task(
    mailer: &Arc<Mutex<TokioMailer>>,
    oauth_client: msal_rs::ConfidentialClient,
    expires_in: u64,
) {
    let mailer = mailer.clone();
    tokio::spawn(async move {
        // initial wait
        sleep(refresh_in_seconds(expires_in)).await;
        loop {
            let (access_token, expires_in) = match request_access_token(&oauth_client).await {
                Ok(rsp) => rsp,
                Err(e) => {
                    log::error!("error acquiring token: {}", e);
                    sleep(Duration::from_secs(RETRY_ACCESS_TOKEN)).await;
                    continue;
                }
            };

            log::info!("succesfully updated access token");
            *mailer.lock().unwrap() =
                mailer_from_access_token(EXCHANGE_SECRET.user.clone(), access_token);
            sleep(refresh_in_seconds(expires_in)).await;
        }
    });
}

#[inline]
fn refresh_in_seconds(token_expires_in: u64) -> Duration {
    Duration::from_secs(token_expires_in / 2)
}

async fn create_oath_client(
    exchange_secret: ExchangeOAuth,
) -> io::Result<msal_rs::ConfidentialClient> {
    let credential = msal_rs::ClientCredential::from_secret(exchange_secret.client_secret);
    let oauth_client = msal_rs::ConfidentialClient::new(
        &exchange_secret.application_id,
        &format!("{}{}", LOGIN_URL, exchange_secret.tenant_id),
        credential,
    )
    .await
    .map_err(map_msal_err)?;
    Ok(oauth_client)
}

async fn request_access_token(
    oauth_client: &msal_rs::ConfidentialClient,
) -> io::Result<(String, u64)> {
    let rsp = oauth_client
        .acquire_token_silent(&[SMTP_SCOPE])
        .await
        .map_err(map_msal_err)?;
    let (Some(access_token), Some(expires_in)) = (rsp.access_token, rsp.expires_in) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "failed, got `None` for access_token",
        ));
    };
    Ok((access_token, expires_in))
}

fn mailer_from_access_token(user: String, access_token: String) -> TokioMailer {
    MAILER_PROTO
        .clone()
        .authentication(vec![Mechanism::Xoauth2])
        .credentials(Credentials::new(user, access_token))
        .pool_config(PoolConfig::default().min_idle(DEFAULT_MIN_IDLE))
        .timeout(Some(DEFAULT_TIMEOUT))
        .build()
}

fn map_msal_err(err: msal_rs::Error) -> io::Error {
    log::error!("error from msal requesting {err}");
    match err {
        msal_rs::Error::Network(e) => io::Error::new(io::ErrorKind::NotConnected, format!("{e}")),
        msal_rs::Error::Jwt(e) => io::Error::new(io::ErrorKind::InvalidInput, format!("{e}")),
        msal_rs::Error::HexDecode(e) => io::Error::new(io::ErrorKind::InvalidData, format!("{e}")),
    }
}
