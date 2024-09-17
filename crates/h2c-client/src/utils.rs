use axum::{
    body::{Body, Bytes},
    http::HeaderValue,
    response::{IntoResponse, Response},
};
use hyper::{header::CONTENT_TYPE, Method, Request, StatusCode, Uri, Version};
use serde::Serialize;

use crate::H2cClient;

pub trait AxumHttpClient<B>
where
    B: hyper::body::Body + Send + Unpin + From<String> + From<Bytes> + 'static,
    B::Data: Send,
    B::Error: std::error::Error + Send + Sync + 'static,
{
    fn client(&self) -> &H2cClient<B>;

    #[allow(async_fn_in_trait)]
    async fn request_json<S: Serialize>(
        &self,
        method: Method,
        endpoint: &Uri,
        data: &S,
    ) -> Response {
        let Ok(body) = serde_json::to_string(data) else {
            log::error!("error serializing json");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let Ok(req) = Request::builder()
            .version(Version::HTTP_2)
            .uri(endpoint)
            .method(method.clone())
            .header(
                CONTENT_TYPE,
                HeaderValue::from_static(mime::APPLICATION_JSON.as_ref()),
            )
            .body(body.into())
        else {
            log::error!("{method} {endpoint} error: failed to build request");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let rsp = match self.client().request(req).await {
            Ok(rsp) => rsp,
            Err(e) => {
                log::error!("{method} {endpoint} error: {e}");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        };
        rsp.into_response()
    }

    #[allow(async_fn_in_trait)]
    async fn request_bytes(&self, method: Method, endpoint: &Uri, data: Bytes) -> Response {
        let Ok(req) = Request::builder()
            .uri(endpoint)
            .method(method.clone())
            .body(data.into())
        else {
            log::error!("{method} {endpoint} error: failed to build request");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let rsp = match self.client().request(req).await {
            Ok(rsp) => rsp,
            Err(e) => {
                log::error!("{method} {endpoint} error: {e}");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        };
        rsp.into_response()
    }
}

impl AxumHttpClient<Body> for H2cClient<Body> {
    #[inline]
    fn client(&self) -> &H2cClient<Body> {
        self
    }
}
