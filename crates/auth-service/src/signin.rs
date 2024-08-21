use crate::{credentials::redirect_to_auth, AppState, CONF};
use axum::{
    extract::State,
    http::HeaderValue,
    response::{IntoResponse, Response},
    Json,
};
use http_body_util::BodyExt;
use hyper::{body::Buf, header::CONTENT_TYPE, Method, Request, StatusCode, Version};
use mime::APPLICATION_JSON;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
pub struct AccountBodyOwned {
    pub email: String,
    pub password: String,
}

/// public api, signin with email password
pub async fn signin_email_password(
    State(state): State<AppState>,
    Json(account): Json<AccountBodyOwned>,
) -> Response {
    let Ok(account) = serde_json::to_string(&account) else {
        log::error!("Error Json serializing AccountBodyOwned");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let req = match Request::builder()
        .version(Version::HTTP_2)
        .method(Method::POST)
        .uri(CONF.db_query_email_password.clone())
        .header(
            CONTENT_TYPE,
            HeaderValue::from_static(APPLICATION_JSON.as_ref()),
        )
        .body(account.into())
    {
        Ok(req) => req,
        Err(e) => {
            log::error!(
                "error building request to check email-password with db: {}",
                e
            );
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    let rsp = match state.db_client.request(req).await {
        Ok(rsp) => rsp,
        Err(e) => {
            log::error!("error requesting check email-password with db: {}", e);
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    if rsp.status().is_success() {
        let Ok(collected) = rsp.into_body().collect().await else {
            log::error!("error requesting check email-password");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let mut rsp = collected.aggregate();
        if rsp.remaining() != 8 {
            log::error!("error requesting check email-password (reading uid bytes)");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        let user_id = rsp.get_u64();
        redirect_to_auth(&state, user_id, &CONF.auth_signin).await
    } else {
        StatusCode::UNAUTHORIZED.into_response()
    }
}
