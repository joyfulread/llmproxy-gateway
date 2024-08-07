use auth::SigninChallengeToken;
use axum::http::StatusCode;
use isahc::HttpClient;

/// The credential api should check whether the code exists.
pub async fn check_credentials(
    client: &HttpClient,
    api_path: &url::Url,
    code: &SigninChallengeToken,
) -> Result<(), StatusCode> {
    let Ok(code) = serde_json::to_string(code) else {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    };
    let Ok(req) = isahc::Request::builder()
        .method(isahc::http::Method::POST)
        .uri(api_path.to_string())
        .header(isahc::http::header::CONTENT_TYPE, "application/json")
        .body(code)
    else {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    };
    let response = match client.send_async(req).await {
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
