use actix_web::{
    delete, get,
    http::{
        header::{AUTHORIZATION, SET_COOKIE},
        StatusCode,
    },
    post, web, HttpRequest, HttpResponse, HttpResponseBuilder, Responder,
};
use auth::{basic::Credentials, RefreshToken};
use base64::{prelude::BASE64_STANDARD, Engine as _};
use jsonwebtoken as jwt;
use rand::{rngs::StdRng, Rng as _};
use reqwest::{Client, Url};
use std::sync::Mutex;

use crate::{
    accounts::{check_signin, check_signup, AccountBody},
    keystore::KeyStore,
    tokens::{
        new_access_token, new_refresh_token, set_cookie_refresh_token, DELETE_COOKIE_REFRESH_TOKEN,
        TOKEN_COOKIE_DOMAIN,
    },
};

pub struct AuthApp {
    pub access_private_key: jwt::EncodingKey,
    pub refresh_private_key: jwt::EncodingKey,
    pub key_store: KeyStore,
    pub signup_api: Url,
    pub signin_api: Url,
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
        let mut jti_bytes = JTIBytes::default();
        self.rng
            .lock()
            .expect("Failed to acquire RNG lock")
            .fill(&mut jti_bytes);
        let jti = BASE64_STANDARD.encode(jti_bytes);
        match new_refresh_token(&self.refresh_private_key, jti, sub) {
            Ok(token) => {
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

    async fn check_signup(&self, credentials: &Credentials) -> Result<u64, (StatusCode, String)> {
        let account_body = AccountBody {
            email: &credentials.user_id,
            password: &credentials.password,
        };
        check_signup(&self.client, &self.signup_api, &account_body).await
    }

    async fn check_signin(&self, credentials: &Credentials) -> Result<u64, StatusCode> {
        let account_body = AccountBody {
            email: &credentials.user_id,
            password: &credentials.password,
        };
        check_signin(&self.client, &self.signin_api, &account_body).await
    }
}

#[post("/signup")]
pub async fn signup(secrets: web::Data<AuthApp>, req: HttpRequest) -> impl Responder {
    let auth_header = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok());

    let Some(credentials) = auth_header.and_then(|value| Credentials::from_header(value).ok())
    else {
        return HttpResponse::Unauthorized().body("");
    };

    let sub = match secrets.check_signup(&credentials).await {
        Ok(sub) => sub,
        Err((status, body)) => return HttpResponseBuilder::new(status).body(body),
    };

    let (Some(refresh_token), Some(access_token)) = (
        secrets.new_refresh_token(sub).await,
        secrets.new_access_token(sub),
    ) else {
        return HttpResponse::InternalServerError().body("");
    };

    HttpResponse::Ok()
        .append_header((
            SET_COOKIE,
            set_cookie_refresh_token(&refresh_token, &TOKEN_COOKIE_DOMAIN).to_string(),
        ))
        .body(access_token)
}

#[post("/signin")]
pub async fn signin(secrets: web::Data<AuthApp>, req: HttpRequest) -> impl Responder {
    let auth_header = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok());

    let Some(credentials) = auth_header.and_then(|value| Credentials::from_header(value).ok())
    else {
        return HttpResponse::Unauthorized().body("");
    };

    let sub = match secrets.check_signin(&credentials).await {
        Ok(sub) => sub,
        Err(status) => return HttpResponseBuilder::new(status).body(""),
    };

    let (Some(refresh_token), Some(access_token)) = (
        secrets.new_refresh_token(sub).await,
        secrets.new_access_token(sub),
    ) else {
        return HttpResponse::InternalServerError().body("");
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
        return HttpResponse::Unauthorized().body("");
    };

    let Ok(jti_bytes) = BASE64_STANDARD.decode(refresh_token.ext.jti.as_bytes()) else {
        return HttpResponse::Unauthorized().body("");
    };

    let Ok(jti_bytes) = jti_bytes.try_into() else {
        return HttpResponse::Unauthorized().body("");
    };

    if secrets.key_store.remove_jti(&jti_bytes).await {
        HttpResponse::Ok()
            .append_header((SET_COOKIE, DELETE_COOKIE_REFRESH_TOKEN.as_str()))
            .body("")
    } else {
        HttpResponse::Unauthorized().body("")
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
        return HttpResponse::InternalServerError().body("");
    };

    let Ok(jti_bytes) = BASE64_STANDARD.decode(refresh_token.ext.jti.as_bytes()) else {
        return HttpResponse::Unauthorized().body("");
    };

    let Ok(jti_bytes) = jti_bytes.try_into() else {
        return HttpResponse::Unauthorized().body("");
    };

    if let Some(true) = secrets.key_store.contains_jti(&jti_bytes).await {
        secrets.new_access_token(refresh_token.sub).map_or_else(
            || HttpResponse::InternalServerError().body(""),
            |token| HttpResponse::Ok().body(token),
        )
    } else {
        HttpResponse::Unauthorized().body("")
    }
}

#[get("/_health")]
pub async fn health() -> HttpResponse {
    HttpResponse::Ok().body("")
}
