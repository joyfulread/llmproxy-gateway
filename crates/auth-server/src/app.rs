use auth::{RandBytes, RefreshToken, SigninChallengeToken};
use axum::body::Body;
use axum::extract::{Request, State};
use axum::response::Response;
use axum::{
    http::{
        header::{AUTHORIZATION, SET_COOKIE},
        StatusCode,
    },
    response::IntoResponse,
};
use base64::{prelude::BASE64_STANDARD, Engine as _};
use h2c_client::H2cClient;
use hyper::Uri;
use keystore::{make_key, KeyStore};
use rand::rngs::StdRng;
use std::sync::{Arc, Mutex};

use crate::CONF;
use crate::{
    tokens::{
        new_access_token, new_refresh_token, set_cookie_refresh_token, DELETE_COOKIE_REFRESH_TOKEN,
    },
    upstream::check_credentials,
};

#[derive(Clone)]
pub struct AuthApp {
    pub access_private_key: Arc<auth::EncodingKey>,
    pub refresh_private_key: Arc<auth::EncodingKey>,
    pub key_store: Arc<KeyStore>,
    pub credentials_api_path: Uri,
    pub client: H2cClient<Body>,
    pub rng: Arc<Mutex<StdRng>>,
}

const REFRESH_PREFIX: &[u8] = b"refresh:";

#[inline]
fn refresh_set_key(sub: u64) -> Vec<u8> {
    make_key(REFRESH_PREFIX, &sub.to_be_bytes())
}

impl AuthApp {
    fn new_access_token(&self, sub: u64) -> Option<String> {
        new_access_token(&self.access_private_key, sub).map_or_else(
            |e| {
                log::error!("Failed to create access token (should NEVER happen): {}", e);
                None
            },
            Some,
        )
    }

    async fn new_refresh_token(&self, sub: u64) -> Option<String> {
        let gen_result = new_refresh_token(
            &self.refresh_private_key,
            sub,
            &mut self.rng.lock().unwrap(),
        );
        match gen_result {
            Ok((token, claims, jti_bytes)) => {
                // write new token to key store
                if !self
                    .key_store
                    .zadd_ex_limit_rm_min(
                        refresh_set_key(sub),
                        claims.exp,
                        &jti_bytes,
                        CONF.refresh_token_valid_for_secs,
                        CONF.max_refresh_token_per_user,
                    )
                    .await
                {
                    return None;
                }
                Some(token)
            }
            Err(e) => {
                log::error!(
                    "Failed to create refresh token (should NEVER happen): {}",
                    e
                );
                None
            }
        }
    }

    async fn check_signin(&self, code: &SigninChallengeToken) -> Result<(), StatusCode> {
        check_credentials(&self.client, &self.credentials_api_path, code).await
    }
}

pub async fn signin(State(app): State<AuthApp>, req: Request) -> impl IntoResponse {
    let Some(code) = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|payload| auth::decode_payload::<SigninChallengeToken>(payload).ok())
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    if let Err(status) = app.check_signin(&code).await {
        return status.into_response();
    };

    let (Some(refresh_token), Some(access_token)) = (
        app.new_refresh_token(code.sub).await,
        app.new_access_token(code.sub),
    ) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let Ok(response) = Response::builder()
        .status(StatusCode::OK)
        .header(
            SET_COOKIE,
            set_cookie_refresh_token(&refresh_token, &CONF.auth_server_domain).to_string(),
        )
        .body(access_token.into())
    else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    response
}

pub async fn signout(State(app): State<AuthApp>, req: Request) -> impl IntoResponse {
    let Some(refresh_token) = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|payload| auth::decode_payload::<RefreshToken>(payload).ok())
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    let Ok(jti_bytes) = BASE64_STANDARD.decode(refresh_token.ext.jti.as_bytes()) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    let Ok(jti_bytes): Result<RandBytes, _> = jti_bytes.try_into() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    if app
        .key_store
        .zrem(refresh_set_key(refresh_token.sub), &jti_bytes)
        .await
    {
        let Ok(response) = Response::builder()
            .status(StatusCode::NO_CONTENT)
            .header(SET_COOKIE, DELETE_COOKIE_REFRESH_TOKEN.as_str())
            .body(().into())
        else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        response
    } else {
        StatusCode::UNAUTHORIZED.into_response()
    }
}

pub async fn refresh(State(app): State<AuthApp>, req: Request) -> impl IntoResponse {
    let Some(refresh_token) = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|payload| auth::decode_payload::<RefreshToken>(payload).ok())
    else {
        log::error!("error decoding refresh token (should NEVER happen)");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let Ok(jti_bytes) = BASE64_STANDARD.decode(refresh_token.ext.jti.as_bytes()) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    let Ok(jti_bytes): Result<RandBytes, _> = jti_bytes.try_into() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    if app
        .key_store
        .zscore(refresh_set_key(refresh_token.sub), &jti_bytes)
        .await
        .is_some()
    // we don't have to verify exp here, that's the gateway's job.
    {
        app.new_access_token(refresh_token.sub).map_or_else(
            || StatusCode::INTERNAL_SERVER_ERROR.into_response(),
            |token| (StatusCode::OK, token).into_response(),
        )
    } else {
        StatusCode::UNAUTHORIZED.into_response()
    }
}
