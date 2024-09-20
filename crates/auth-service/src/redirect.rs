use auth::{redis::signin_redis_key, SigninChallengeToken};
use axum::response::{IntoResponse, Response};
use endpoints::DB_USER;
use h2c_client::utils::AxumHttpClient as _;
use http_body_util::BodyExt as _;
use hyper::{body::Buf as _, header::LOCATION, Method, StatusCode, Uri};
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
        let rsp = self
            .db_client
            .request_json(method, &DB_USER, account)
            .await;

        if rsp.status().is_success() {
            let Ok(collected) = rsp.into_body().collect().await else {
                log::error!("error reading userid from db_user");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };
            let mut rsp = collected.aggregate();
            if rsp.remaining() != u32::BITS as usize / 8 {
                log::error!("error reading userid from db_user (not 4 bytes)");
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
