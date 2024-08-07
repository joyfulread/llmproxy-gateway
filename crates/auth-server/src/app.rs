use actix_web::{
    delete, get,
    http::{
        header::{AUTHORIZATION, SET_COOKIE},
        StatusCode,
    },
    post, web, HttpRequest, HttpResponse, HttpResponseBuilder, Responder,
};
use auth::{RefreshToken, SigninChallengeToken};
use base64::{prelude::BASE64_STANDARD, Engine as _};

use rand::rngs::StdRng;
use reqwest::{Client, Url};
use std::sync::Mutex;

use crate::{
    keystore::KeyStore,
    tokens::{
        new_access_token, new_refresh_token, set_cookie_refresh_token, DELETE_COOKIE_REFRESH_TOKEN,
        TOKEN_COOKIE_DOMAIN,
    },
    upstream::check_credentials,
};

pub struct AuthApp {
    pub access_private_key: auth::EncodingKey,
    pub refresh_private_key: auth::EncodingKey,
    pub key_store: KeyStore,
    pub credentials_api: Url,
    pub client: Client,
    pub rng: Mutex<StdRng>,
}

pub type JTIBytes = [u8; 16];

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
            Ok((token, jti_bytes)) => {
                // write new token to key store
                self.key_store.insert_jti(&jti_bytes).await;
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
        check_credentials(&self.client, &self.credentials_api, code).await
    }
}

#[post("/signin")]
pub async fn signin(secrets: web::Data<AuthApp>, req: HttpRequest) -> impl Responder {
    let Some(code) = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|payload| auth::decode_payload::<SigninChallengeToken>(payload).ok())
    else {
        return HttpResponse::Unauthorized().finish();
    };

    if let Err(status) = secrets.check_signin(&code).await {
        return HttpResponseBuilder::new(status).finish();
    };

    let (Some(refresh_token), Some(access_token)) = (
        secrets.new_refresh_token(code.sub).await,
        secrets.new_access_token(code.sub),
    ) else {
        return HttpResponse::InternalServerError().finish();
    };

    HttpResponse::Ok()
        .append_header((
            SET_COOKIE,
            set_cookie_refresh_token(&refresh_token, &TOKEN_COOKIE_DOMAIN).to_string(),
        ))
        .body(access_token)
}

#[delete("/refresh")]
pub async fn signout(secrets: web::Data<AuthApp>, req: HttpRequest) -> impl Responder {
    let Some(refresh_token) = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|payload| auth::decode_payload::<RefreshToken>(payload).ok())
    else {
        return HttpResponse::Unauthorized().finish();
    };

    let Ok(jti_bytes) = BASE64_STANDARD.decode(refresh_token.ext.jti.as_bytes()) else {
        return HttpResponse::Unauthorized().finish();
    };

    let Ok(jti_bytes) = jti_bytes.try_into() else {
        return HttpResponse::Unauthorized().finish();
    };

    if secrets.key_store.remove_jti(&jti_bytes).await {
        HttpResponse::NoContent()
            .append_header((SET_COOKIE, DELETE_COOKIE_REFRESH_TOKEN.as_str()))
            .finish()
    } else {
        HttpResponse::Unauthorized().finish()
    }
}

#[post("/refresh")]
pub async fn refresh(secrets: web::Data<AuthApp>, req: HttpRequest) -> impl Responder {
    let Some(refresh_token) = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|payload| auth::decode_payload::<RefreshToken>(payload).ok())
    else {
        log::error!("error decoding refresh token (should NEVER happen)");
        return HttpResponse::InternalServerError().finish();
    };

    let Ok(jti_bytes) = BASE64_STANDARD.decode(refresh_token.ext.jti.as_bytes()) else {
        return HttpResponse::Unauthorized().finish();
    };

    let Ok(jti_bytes) = jti_bytes.try_into() else {
        return HttpResponse::Unauthorized().finish();
    };

    if let Some(true) = secrets.key_store.contains_jti(&jti_bytes).await {
        secrets.new_access_token(refresh_token.sub).map_or_else(
            || HttpResponse::InternalServerError().finish(),
            |token| HttpResponse::Ok().body(token),
        )
    } else {
        HttpResponse::Unauthorized().finish()
    }
}

#[get("/_health")]
pub async fn health() -> HttpResponse {
    HttpResponse::Ok().finish()
}
