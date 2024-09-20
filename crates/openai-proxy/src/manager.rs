use crate::{openai::headers::RateLimitInfo, AppState};
use axum::response::Response;
use endpoints::KEY_MANAGER_UPDATE_RATE_LIMIT;
use h2c_client::utils::AxumHttpClient as _;
use hyper::Method;

impl AppState {
    pub async fn manager_update_rate_limit(&self, rate_limit_info: &RateLimitInfo) -> Response {
        self.manager
            .request_json(
                Method::POST,
                &KEY_MANAGER_UPDATE_RATE_LIMIT,
                rate_limit_info,
            )
            .await
    }
}
