use auth::SigninChallengeToken;
use axum::{
    body::Body,
    http::{HeaderValue, StatusCode},
};
use h2c_client::H2cClient;
use hyper::{header, Method, Request, Uri, Version};
use mime::APPLICATION_JSON;

/// The credential api should check whether the code exists.
pub async fn check_credentials(
    client: &H2cClient<Body>,
    api_path: &Uri,
    code: &SigninChallengeToken,
) -> Result<(), StatusCode> {
    let Ok(code) = serde_json::to_string(code) else {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    };
    let Ok(req) = Request::builder()
        .version(Version::HTTP_2)
        .method(Method::POST)
        .uri(api_path)
        .header(
            header::CONTENT_TYPE,
            HeaderValue::from_static(APPLICATION_JSON.as_ref()),
        )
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
