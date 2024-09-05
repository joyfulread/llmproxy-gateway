use std::{ops::DerefMut, str::FromStr, sync::LazyLock};

use crate::{
    captcha::read_token_from_body, is_valid::is_valid_pswd, redirect::AccountInfo, AppState, CONF,
};
use axum::{
    extract::{self, Query, State},
    http::HeaderValue,
    response::{IntoResponse, Response},
};
use axum_extra::{
    headers::{authorization::Basic, Authorization},
    TypedHeader,
};
use email_service::{
    lettre::{message::Mailbox, Address},
    Mail,
};
use hyper::{header::CONTENT_TYPE, Method, Request, StatusCode, Version};
use mime::APPLICATION_JSON;
use net_parse::LLMPROXY_GATEWAY_IP;
use rand::{distributions::Alphanumeric, Rng};
use serde::Deserialize;

const SIGNUP_PREFIX: &[u8] = b"sign-up:";
const SUBJECT: &str = "欢迎注册LLM4FREE🤗";
const CODE: &str = "code";
const PASSWORD: &str = "password";
const TEMPLATE: &str = include_str!("signup_template.html");
static PARTIAL_TEMPLATE: LazyLock<String> = LazyLock::new(|| {
    TEMPLATE.replace(
        "{{verification_code_duration}}",
        &format!("{}", CONF.verification_code_valid_duration / 60),
    )
});

#[inline]
fn signup_mail_body(code: &str) -> String {
    PARTIAL_TEMPLATE.replace("{{verification_code}}", code)
}

const SIGNUP_ACTION: &str = "signup";

/// This should be protected be gateway rate limiter.
pub async fn email_signup(
    State(state): State<AppState>,
    TypedHeader(account): TypedHeader<Authorization<Basic>>,
    request: extract::Request,
) -> Response {
    let (parts, body) = request.into_parts();
    let remote_ip = parts
        .headers
        .get(LLMPROXY_GATEWAY_IP)
        .and_then(|h| h.to_str().ok());
    let Some(captcha_token) = read_token_from_body(body).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    // check password format.
    if let Err(e) = is_valid_pswd(account.password(), &CONF.password_config) {
        return (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()).into_response();
    }

    // check email format.
    let Ok(to_mail) = Address::from_str(account.username()) else {
        return (StatusCode::UNPROCESSABLE_ENTITY, "invalid email address").into_response();
    };

    // check captcha.
    if !state
        .verify_captcha_token(
            &captcha_token,
            SIGNUP_ACTION,
            &CONF.captcha_expected_hostnames,
            remote_ip,
        )
        .await
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }

    // check if account already exists.
    match state.query_account_exists(account.username()).await {
        Ok(true) => {
            return (StatusCode::UNPROCESSABLE_ENTITY, "account exists").into_response();
        }
        Ok(false) => {}
        Err(code) => return code.into_response(),
    }

    // generate email verification code.
    let code = state
        .rng
        .lock()
        .unwrap()
        .deref_mut()
        .sample_iter(&Alphanumeric)
        .take(CONF.verification_code_length)
        .map(char::from)
        .collect::<String>();

    // register code.
    if !state
        .key_store
        .hset_ex(
            signup_redis_key(SIGNUP_PREFIX, account.username().as_bytes()),
            &[(PASSWORD, account.password()), (CODE, &code)],
            CONF.verification_code_valid_duration,
        )
        .await
    {
        log::error!("failed to register email verification code to redis");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    // send verification code to email.
    if state.send_verification_email(to_mail, &code).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    StatusCode::OK.into_response()
}

/// Code in query string.
#[derive(Deserialize)]
pub struct Code {
    code: String,
}

/// Handler to check verification code.
pub async fn email_signup_verify(
    State(state): State<AppState>,
    TypedHeader(verify): TypedHeader<Authorization<Basic>>,
    Query(code): Query<Code>,
) -> Response {
    let key = signup_redis_key(SIGNUP_PREFIX, verify.username().as_bytes());
    let Some(data) = state.key_store.hgetall(&key).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !data.get(CODE).is_some_and(|c| c == &code.code) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !data
        .get(PASSWORD)
        .is_some_and(|pswd| pswd == verify.password())
    {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            "inconsistent account info, try again",
        )
            .into_response();
    }
    state.key_store.del(key).await;
    state
        .post_email_password_to_db(
            &AccountInfo {
                email: verify.username(),
                password: verify.password(),
            },
            &CONF.db_signup_email_password,
            &CONF.auth_signin,
        )
        .await
}

impl AppState {
    async fn query_account_exists(&self, username: &str) -> Result<bool, StatusCode> {
        let Ok(req) = Request::builder()
            .version(Version::HTTP_2)
            .method(Method::POST)
            .uri(&CONF.db_query_email)
            .body(username.to_string().into())
        else {
            log::error!("failed to build check email existence");
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        };
        let Ok(rsp) = self.db_client.request(req).await else {
            log::error!("failed to check email existence");
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        };
        match rsp.status() {
            StatusCode::OK => Ok(true),
            StatusCode::NOT_FOUND => Ok(false),
            other_code => Err(other_code),
        }
    }

    async fn send_verification_email(&self, to_mail: Address, code: &str) -> Result<(), ()> {
        // prepare mail.
        let Ok(mail) = serde_json::to_string(&Mail {
            from: CONF.support_mailbox.clone(),
            to: Mailbox::new(None, to_mail),
            subject: SUBJECT.into(),
            body: signup_mail_body(code),
        }) else {
            log::error!("failed to serialize mail");
            return Err(());
        };
        let Ok(req) = Request::builder()
            .version(Version::HTTP_2)
            .method(Method::POST)
            .uri(&CONF.email_service_uri)
            .header(
                CONTENT_TYPE,
                HeaderValue::from_static(APPLICATION_JSON.as_ref()),
            )
            .body(mail.into())
        else {
            log::error!("failed to build send mail request");
            return Err(());
        };

        // send mail.
        let Ok(rsp) = self.email_client.request(req).await else {
            log::error!("failed to contact mail service");
            return Err(());
        };
        if !rsp.status().is_success() {
            log::error!("failed to send mail to user, code: {}", rsp.status());
            return Err(());
        }

        Ok(())
    }
}

fn signup_redis_key(prefix: &'static [u8], key: &[u8]) -> Vec<u8> {
    let mut token_key = Vec::with_capacity(prefix.len() + key.len());
    token_key.extend_from_slice(prefix);
    token_key.extend_from_slice(key);
    token_key
}
