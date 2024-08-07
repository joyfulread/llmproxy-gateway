use actix_web::http::StatusCode;
use auth::SigninChallengeToken;
use reqwest::{Client, Url};

/// The credential api should check whether the code exists.
pub async fn check_credentials(
    client: &Client,
    api: &Url,
    code: &SigninChallengeToken,
) -> Result<(), StatusCode> {
    let response = match client.post(api.clone()).json(code).send().await {
        Ok(rsp) => rsp,
        Err(e) => {
            log::error!("credential api {} request error: {}", api, e);
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };

    if response.status().is_success() {
        Ok(())
    } else {
        Err(StatusCode::UNAUTHORIZED)
    }
}
