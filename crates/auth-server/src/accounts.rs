use actix_web::http::StatusCode;
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub struct AccountBody<'a> {
    pub email: &'a str,
    pub password: &'a str,
}

#[derive(Serialize, Deserialize)]
pub struct AccountBodyOwned {
    pub email: String,
    pub password: String,
}

pub async fn check_signup(
    client: &Client,
    signup_api: &Url,
    account_info: &AccountBodyOwned,
) -> Result<u64, (StatusCode, String)> {
    let body = match serde_json::to_string(account_info) {
        Ok(body) => body,
        Err(e) => {
            log::error!("error serializing AccountBody (should NEVER happen): {}", e);
            return Err((StatusCode::INTERNAL_SERVER_ERROR, "".into()));
        }
    };

    let response = match client.post(signup_api.clone()).body(body).send().await {
        Ok(rsp) => rsp,
        Err(e) => {
            log::warn!("signup api request error: {}", e);
            return Err((StatusCode::INTERNAL_SERVER_ERROR, "".into()));
        }
    };

    let status_code = response.status();
    let text = match response.text().await {
        Ok(text) => text,
        Err(e) => {
            log::warn!("signin api error receiving text: {}", e);
            return Err((StatusCode::INTERNAL_SERVER_ERROR, "".into()));
        }
    };

    if status_code.is_success() {
        text.parse::<u64>().map_err(|e| {
            log::warn!("error parsing use id from signup api: {}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, "".into())
        })
    } else {
        match status_code {
            reqwest::StatusCode::UNPROCESSABLE_ENTITY => Err((StatusCode::UNAUTHORIZED, text)),
            code => {
                log::warn!("signup api unknown code: {}", code);
                Err((StatusCode::INTERNAL_SERVER_ERROR, "".into()))
            }
        }
    }
}

pub async fn check_signin<'a>(
    client: &Client,
    signin_api: &Url,
    account_info: &AccountBody<'a>,
) -> Result<u64, StatusCode> {
    let body = match serde_json::to_string(account_info) {
        Ok(body) => body,
        Err(e) => {
            log::error!("error serializing AccountBody (should NEVER happen): {}", e);
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };

    let response = match client.post(signin_api.clone()).body(body).send().await {
        Ok(rsp) => rsp,
        Err(e) => {
            log::warn!("signin api request error: {}", e);
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };

    if response.status().is_success() {
        let text = match response.text().await {
            Ok(text) => text,
            Err(e) => {
                log::warn!("signin api error receiving text: {}", e);
                return Err(StatusCode::INTERNAL_SERVER_ERROR);
            }
        };
        text.parse::<u64>().map_err(|e| {
            log::warn!("error parsing use id from signin api: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR
        })
    } else {
        match response.status() {
            reqwest::StatusCode::UNAUTHORIZED => Err(StatusCode::UNAUTHORIZED),
            _ => {
                log::warn!("signin api unknown code: {}", response.status());
                Err(StatusCode::INTERNAL_SERVER_ERROR)
            }
        }
    }
}
