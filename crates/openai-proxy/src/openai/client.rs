use std::marker::PhantomData;

use super::{
    chat_completion::wrap_chat_completion_request_body,
    error::{map_deserialization_error, OpenAIError, WrappedError},
};
use http_body_util::BodyExt as _;
use hyper::{
    body::{Body, Incoming},
    Request, Response,
};
use quic_proxy::HttpClient;
use serde::Deserialize;

/// Client is a container for config, and http_client
/// used to make API calls.
pub struct Client<B, H: HttpClient<B>> {
    http_client: H,
    body: PhantomData<B>,
}

#[derive(Deserialize)]
pub struct OpenAiCredential {
    api_key: String,
    org_id: Option<String>,
    project_id: Option<String>,
}

impl<B, H: HttpClient<B>> Client<B, H>
where
    B: Body + Send + 'static + Unpin + Default,
{
    pub fn new(http_client: H) -> Self {
        Self {
            http_client,
            body: Default::default(),
        }
    }

    pub async fn chat_completion(
        &self,
        body: B,
        cred: &OpenAiCredential,
    ) -> Result<Response<Incoming>, OpenAIError> {
        let request = wrap_chat_completion_request_body(
            body,
            &cred.api_key,
            cred.org_id.as_deref(),
            cred.project_id.as_deref(),
        )?;
        self.send_request(request).await
    }

    async fn send_request(&self, request: Request<B>) -> Result<Response<Incoming>, OpenAIError>
    where
        B: Body,
    {
        let client = &self.http_client;
        let response = client
            .request(request)
            .await
            .map_err(OpenAIError::Request)?;
        let status = response.status();

        // Deserialize response body from either error object or actual response object
        if !status.is_success() {
            let bytes = response
                .into_body()
                .collect()
                .await
                .map(|c| c.to_bytes())
                .map_err(OpenAIError::RequestHyper)?;

            let wrapped_error: WrappedError = serde_json::from_slice(bytes.as_ref())
                .map_err(|e| map_deserialization_error(e, bytes.as_ref()))?;

            return Err(OpenAIError::ApiError {
                code: status,
                response: bytes,
                error: wrapped_error.error,
            });
        }

        Ok(response)
    }
}
