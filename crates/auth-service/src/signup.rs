use std::{ops::DerefMut, str::FromStr};

use crate::{
    captcha::read_token_from_body,
    credentials::{post_email_password_to_db, AccountInfo},
    is_valid::is_valid_pswd,
    AppState, CONF,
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
use keystore::make_key;
use mime::APPLICATION_JSON;
use net_parse::LLMPROXY_GATEWAY_IP;
use rand::{distributions::Alphanumeric, Rng};
use serde::Deserialize;

const SIGNUP_PREFIX: &[u8] = b"signup:";
const SUBJECT: &str = "欢迎注册LLM4FREE🤗";
const CODE: &str = "code";
const PASSWORD: &str = "password";

fn signup_mail_body(code: &str) -> String {
    format!(
        r#"<h2>感谢注册LLM4FREE🤗</h2>
            您的注册验证码是（有效期：{}分钟）：
            </br>
            <p class="code">
                <b>{}</b>
            </p>
            <p>
            （切勿转发他人）
            </p>

            <style>
            .code {{
                text-align: center;
                padding: 20px;
                background-color: #eeeeee;
            }}
            </style>
        "#,
        CONF.verification_code_valid_duration / 60,
        code,
    )
}

const SIGNUP_ACTION: &str = "signup";

/// this should be protected be gateway rate limiter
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

    // check password.
    if let Err(e) = is_valid_pswd(account.password(), &CONF.password_config) {
        return (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()).into_response();
    }

    // check email
    let Ok(to_mail) = Address::from_str(account.username()) else {
        return (StatusCode::UNPROCESSABLE_ENTITY, "invalid email address").into_response();
    };

    // check if account already exists
    let Ok(req) = Request::builder()
        .version(Version::HTTP_2)
        .method(Method::POST)
        .uri(&CONF.db_query_email)
        .body(account.username().to_string().into())
    else {
        log::error!("failed to build check email existence");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Ok(rsp) = state.db_client.request(req).await else {
        log::error!("failed to check email existence");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    match rsp.status() {
        StatusCode::OK => {
            return (StatusCode::UNPROCESSABLE_ENTITY, "account already exists").into_response();
        }
        StatusCode::NOT_FOUND => {}
        other_code => return other_code.into_response(),
    }

    // generate code
    let code = state
        .rng
        .lock()
        .unwrap()
        .deref_mut()
        .sample_iter(&Alphanumeric)
        .take(CONF.verification_code_length)
        .map(char::from)
        .collect::<String>();

    // prepare mail
    let Ok(mail) = serde_json::to_string(&Mail {
        from: CONF.support_mailbox.clone(),
        to: Mailbox::new(None, to_mail),
        subject: SUBJECT.into(),
        body: signup_mail_body(&code),
    }) else {
        log::error!("failed to serialize mail");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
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
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    // send mail
    let Ok(rsp) = state.email_client.request(req).await else {
        log::error!("failed to contact mail service");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if !rsp.status().is_success() {
        log::error!("failed to send mail to user, code: {}", rsp.status());
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    // register code
    if !state
        .key_store
        .hset_ex(
            make_key(SIGNUP_PREFIX, account.username().as_bytes()),
            &[(PASSWORD, account.password()), (CODE, &code)],
            CONF.verification_code_valid_duration,
        )
        .await
    {
        log::error!("failed to register email verification code to redis");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    StatusCode::OK.into_response()
}

#[derive(Deserialize)]
pub struct Code {
    code: String,
}

pub async fn email_signup_verify(
    State(state): State<AppState>,
    TypedHeader(verify): TypedHeader<Authorization<Basic>>,
    Query(code): Query<Code>,
) -> Response {
    let key = make_key(SIGNUP_PREFIX, verify.username().as_bytes());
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
    post_email_password_to_db(
        &state,
        &AccountInfo {
            email: verify.username(),
            password: verify.password(),
        },
        &CONF.db_signup_email_password,
        &CONF.auth_signin,
    )
    .await
}
