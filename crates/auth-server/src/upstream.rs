use auth::SigninChallengeToken;
use axum::{body::Body, http::StatusCode};
use h2c_client::H2cClient;
use hyper::{header, Method, Request};

const JSON_TYPE: &str = "application/json";

/// The credential api should check whether the code exists.
pub async fn check_credentials(
    client: &H2cClient<Body>,
    api_path: &url::Url,
    code: &SigninChallengeToken,
) -> Result<(), StatusCode> {
    let Ok(code) = serde_json::to_string(code) else {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    };
    let Ok(req) = Request::builder()
        .method(Method::POST)
        .uri(api_path.path())
        .header(header::CONTENT_TYPE, JSON_TYPE)
        .body(code.into())
    else {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    };
    let response = match client.request(req).await {
        Ok(rsp) => rsp,
        Err(e) => {
            log::error!("credential api {} request error: {}", api_path, e);
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };

    if response.status().is_success() {
        Ok(())
    } else {
        Err(StatusCode::UNAUTHORIZED)
    }
}
