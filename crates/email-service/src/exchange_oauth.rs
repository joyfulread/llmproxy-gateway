use crate::{
    opts::ExchangeOAuth, TokioMailer, DEFAULT_MIN_IDLE, DEFAULT_TIMEOUT, EXCHANGE_SECRET,
    MAILER_PROTO,
};
use lettre::transport::smtp::{
    authentication::{Credentials, Mechanism},
    PoolConfig,
};
use std::{
    io,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    sync::watch::{self, Receiver},
    time::sleep,
};

const LOGIN_URL: &str = "https://login.microsoftonline.com/";
const RETRY_ACCESS_TOKEN: u64 = 5;
const SMTP_SCOPE: &str = "https://outlook.office365.com/.default";

/// Update mailer upon new access_token
pub fn spawn_mailer_update(mailer: &Arc<Mutex<TokioMailer>>, mut access_token: Receiver<String>) {
    let mailer = mailer.clone();
    tokio::spawn(async move {
        loop {
            if access_token.changed().await.is_err() {
                break;
            }
            log::info!("succesfully updated access token");
            let new_mailer = mailer_from_access_token(
                EXCHANGE_SECRET.user.clone(),
                access_token.borrow_and_update().clone(),
            );
            *mailer.lock().unwrap() = new_mailer;
        }
    });
}

/// Updates access_token and provider mailer.
pub async fn access_token_provider(
    exchange_secret: ExchangeOAuth,
) -> io::Result<watch::Receiver<String>> {
    let credential = msal_rs::ClientCredential::from_secret(exchange_secret.client_secret);
    let oauth_client = msal_rs::ConfidentialClient::new(
        &exchange_secret.application_id,
        &format!("{}{}", LOGIN_URL, exchange_secret.tenant_id),
        credential,
    )
    .await
    .map_err(map_msal_err)?;

    // We require this initial request to succeed.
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

    let (tx, rx) = watch::channel(access_token);

    // refresh task
    tokio::spawn(async move {
        // refresh per half an hour (since d is usually 3600)
        let mut refresh_in = expires_in / 2;
        loop {
            sleep(Duration::from_secs(refresh_in)).await;

            let rsp = match oauth_client.acquire_token_silent(&[SMTP_SCOPE]).await {
                Ok(rsp) => rsp,
                Err(e) => {
                    log::error!("error acquiring token: {}", e);
                    refresh_in = RETRY_ACCESS_TOKEN;
                    continue;
                }
            };

            if let (Some(access_token), Some(expires_in)) = (rsp.access_token, rsp.expires_in) {
                if tx.send(access_token).is_err() {
                    break;
                }
                refresh_in = expires_in / 2;
            } else {
                log::error!("error acquiring: got `None`");
                refresh_in = RETRY_ACCESS_TOKEN;
            }
        }
    });

    Ok(rx)
}

pub fn mailer_from_access_token(user: String, access_token: String) -> TokioMailer {
    MAILER_PROTO
        .clone()
        .authentication(vec![Mechanism::Xoauth2])
        .credentials(Credentials::new(user, access_token))
        .pool_config(PoolConfig::default().min_idle(DEFAULT_MIN_IDLE))
        .timeout(Some(DEFAULT_TIMEOUT))
        .build()
}

fn map_msal_err(err: msal_rs::Error) -> io::Error {
    match err {
        msal_rs::Error::Network(e) => io::Error::new(io::ErrorKind::NotConnected, format!("{e}")),
        msal_rs::Error::Jwt(e) => io::Error::new(io::ErrorKind::InvalidInput, format!("{e}")),
        msal_rs::Error::HexDecode(e) => io::Error::new(io::ErrorKind::InvalidData, format!("{e}")),
    }
}
