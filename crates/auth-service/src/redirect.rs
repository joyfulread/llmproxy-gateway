use auth::{redis::signin_redis_key, SigninChallengeToken};
use axum::{
    http::HeaderValue,
    response::{IntoResponse, Response},
};
use endpoints::DB_USER;
use http_body_util::BodyExt as _;
use hyper::{
    body::Buf as _,
    header::{CONTENT_TYPE, LOCATION},
    Method, Request, StatusCode, Uri, Version,
};
use mime::APPLICATION_JSON;
use serde::Serialize;

use crate::{AppState, AUTH_PRIVATE_KEY, CONF};

#[derive(Serialize)]
pub struct AccountInfo<'a> {
    pub email: &'a str,
    pub password: &'a str,
}

// redirect related
impl AppState {
    /// Post email password to db, and get user id, and redirect user to
    /// auth server.
    ///
    /// Use different uri for create and query, but both use `POST`.
    pub async fn db_user(
        &self,
        method: Method,
        account: &AccountInfo<'_>,
        redirect_url: &Uri,
    ) -> Response {
        let Ok(account) = serde_json::to_string(account) else {
            log::error!("Error Json serializing AccountInfo");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let req = match Request::builder()
            .version(Version::HTTP_2)
            .method(method)
            .uri(&*DB_USER)
            .header(
                CONTENT_TYPE,
                HeaderValue::from_static(APPLICATION_JSON.as_ref()),
            )
            .body(account.into())
        {
            Ok(req) => req,
            Err(e) => {
                log::error!("error building request to db_user: {}", e);
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        };

        let rsp = match self.db_client.request(req).await {
            Ok(rsp) => rsp,
            Err(e) => {
                log::error!("error making request to db_user: {}", e);
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        };

        if rsp.status().is_success() {
            let Ok(collected) = rsp.into_body().collect().await else {
                log::error!("error reading userid from db_user");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };
            let mut rsp = collected.aggregate();
            if rsp.remaining() != u32::BITS as usize / 8 {
                log::error!("error reading userid from db_user (not 8 bytes)");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
            let user_id = rsp.get_u32();
            self.redirect_to_auth(user_id, redirect_url).await
        } else {
            rsp.into_response()
        }
    }

    pub(crate) async fn redirect_to_auth(&self, user_id: u32, uri: &Uri) -> Response {
        // generate sign in challenge token valid
        let (claims, code) = SigninChallengeToken::new(
            user_id,
            CONF.signin_challenge_valid_for,
            &mut rand::thread_rng(),
        );
        let token = auth::encode_claims(&claims, &AUTH_PRIVATE_KEY).unwrap();

        // register challenge
        if !self
            .key_store
            .set_ex(&signin_redis_key(code), CONF.signin_challenge_valid_for)
            .await
        {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }

        // redirect to auth service for the user to finish signin.
        (
            StatusCode::SEE_OTHER,
            [(LOCATION, format!("{}?code={}", uri, token))],
        )
            .into_response()
    }
}
