use std::pin::Pin;

use crate::error::{map_deserialization_error, OpenAIError, WrappedError};
use async_openai::config::Config;
use eventsource_stream::{Event, Eventsource};
use futures::{Stream, StreamExt as _};
use http_body_util::{BodyExt as _, Full};
use hyper::{
    body::{Bytes, Incoming},
    HeaderMap, Method, Request, Response, StatusCode,
};
use quic_proxy::HttpClient;
use serde::{de::DeserializeOwned, Serialize};
use url::Url;

/// Client is a container for config, backoff and http_client
/// used to make API calls.
pub struct Client<H: HttpClient<Full<Bytes>>, C: Config> {
    http_client: H,
    config: C,
    backoff: backoff::ExponentialBackoff,
}

impl<H: HttpClient<Full<Bytes>>, C: Config> Client<H, C> {
    pub fn new(http_client: H, config: C) -> Self {
        Self {
            http_client,
            config,
            backoff: Default::default(),
        }
    }

    /// Make a POST request to {path} and deserialize the response body
    pub(crate) async fn post<I, O>(&self, path: &str, request: I) -> Result<(O, Bytes), OpenAIError>
    where
        I: Serialize,
        O: DeserializeOwned,
    {
        let request_maker = || async { request_maker(Method::POST, &request, path, &self.config) };
        self.execute(request_maker).await
    }

    /// Make HTTP POST request to receive SSE
    pub(crate) async fn post_stream<I, O>(
        &self,
        path: &str,
        request: I,
    ) -> Pin<Box<dyn Stream<Item = Result<(Option<O>, Event), OpenAIError>> + Send>>
    where
        I: Serialize,
        O: DeserializeOwned + std::marker::Send + 'static,
    {
        let request_maker = || async { request_maker(Method::POST, &request, path, &self.config) };
        let incoming = self.execute_raw(request_maker).await;
        stream(incoming).await
    }

    /// Execute a HTTP request and retry on rate limit
    ///
    /// request_maker serves one purpose: to be able to create request again
    /// to retry API call after getting rate limited. request_maker is async because
    /// reqwest::multipart::Form is created by async calls to read files for uploads.
    async fn execute<O, M, Fut>(&self, request_maker: M) -> Result<(O, Bytes), OpenAIError>
    where
        O: DeserializeOwned,
        M: Fn() -> Fut,
        Fut: core::future::Future<Output = Result<Request<Full<Bytes>>, OpenAIError>>,
    {
        let bytes = self
            .execute_raw(request_maker)
            .await?
            .into_body()
            .collect()
            .await
            .map(|c| c.to_bytes())
            .map_err(OpenAIError::RequestHyper)?;

        let response: O = serde_json::from_slice(bytes.as_ref())
            .map_err(|e| map_deserialization_error(e, bytes.as_ref()))?;

        Ok((response, bytes))
    }

    /// Execute a HTTP request and retry on rate limit
    ///
    /// request_maker serves one purpose: to be able to create request again
    /// to retry API call after getting rate limited. request_maker is async because
    /// reqwest::multipart::Form is created by async calls to read files for uploads.
    async fn execute_raw<M, Fut>(&self, request_maker: M) -> Result<Response<Incoming>, OpenAIError>
    where
        M: Fn() -> Fut,
        Fut: core::future::Future<Output = Result<Request<Full<Bytes>>, OpenAIError>>,
    {
        let client = &self.http_client;

        backoff::future::retry(self.backoff.clone(), || async {
            let request = request_maker().await.map_err(backoff::Error::Permanent)?;
            let response = client
                .request(request)
                .await
                .map_err(OpenAIError::Request)
                .map_err(backoff::Error::Permanent)?;

            let status = response.status();

            // Deserialize response body from either error object or actual response object
            if !status.is_success() {
                let bytes = response
                    .into_body()
                    .collect()
                    .await
                    .map(|c| c.to_bytes())
                    .map_err(OpenAIError::RequestHyper)
                    .map_err(backoff::Error::Permanent)?;

                let wrapped_error: WrappedError = serde_json::from_slice(bytes.as_ref())
                    .map_err(|e| map_deserialization_error(e, bytes.as_ref()))
                    .map_err(backoff::Error::Permanent)?;

                if status == StatusCode::TOO_MANY_REQUESTS
                        // API returns 429 also when:
                        // "You exceeded your current quota, please check your plan and billing details."
                        && wrapped_error.error.r#type != Some("insufficient_quota".to_string())
                {
                    // Rate limited retry...
                    log::warn!("Rate limited: {}", wrapped_error.error.message);
                    return Err(backoff::Error::Transient {
                        err: OpenAIError::ApiError {
                            code: status,
                            response: bytes,
                            error: wrapped_error.error,
                        },
                        retry_after: None,
                    });
                } else {
                    return Err(backoff::Error::Permanent(OpenAIError::ApiError {
                        code: status,
                        response: bytes,
                        error: wrapped_error.error,
                    }));
                }
            }

            Ok(response)
        })
        .await
    }
}

pub(crate) async fn stream<O>(
    event_source: Result<Response<Incoming>, OpenAIError>,
) -> Pin<Box<dyn Stream<Item = Result<(Option<O>, Event), OpenAIError>> + Send>>
where
    O: DeserializeOwned + std::marker::Send + 'static,
{
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();

    tokio::spawn(async move {
        let mut event_source = match event_source {
            Ok(s) => s.into_body().into_data_stream().eventsource(),
            Err(e) => {
                if let Err(_e) = tx.send(Err(e)) {
                    // rx dropped
                    return;
                }
                return;
            }
        };
        while let Some(ev) = event_source.next().await {
            match ev {
                Err(e) => {
                    let _ = tx.send(Err(OpenAIError::StreamError(e.to_string())));
                    break;
                }
                Ok(event) => {
                    if event.data == "[DONE]" {
                        let _ = tx.send(Ok((None, event)));
                        break;
                    }

                    let response = match serde_json::from_str::<O>(&event.data) {
                        Err(e) => {
                            let _ =
                                tx.send(Err(map_deserialization_error(e, event.data.as_bytes())));
                            break;
                        }
                        Ok(output) => output,
                    };

                    if let Err(_e) = tx.send(Ok((Some(response), event))) {
                        // rx dropped
                        break;
                    }
                }
            }
        }
    });

    Box::pin(tokio_stream::wrappers::UnboundedReceiverStream::new(rx))
}

fn request_maker<C: Config, I: Serialize>(
    method: Method,
    request: &I,
    path: &str,
    config: &C,
) -> Result<Request<Full<Bytes>>, OpenAIError> {
    let body = serde_json::to_vec(&request).map_err(OpenAIError::JSONSerialize)?;
    let mut req = Request::new(Full::new(Bytes::from(body)));
    *req.method_mut() = method;
    let mut url: Url = config
        .url(path)
        .parse()
        .map_err(|e| OpenAIError::InvalidArgument(format!("invalid path {e}")))?;
    url.query_pairs_mut().extend_pairs(config.query());
    *req.uri_mut() = url
        .as_str()
        .parse()
        .map_err(|e| OpenAIError::InvalidArgument(format!("invalid path {e}")))?;
    replace_headers(req.headers_mut(), config.headers());
    Ok(req)
}

fn replace_headers(dst: &mut HeaderMap, src: HeaderMap) {
    // IntoIter of HeaderMap yields (Option<HeaderName>, HeaderValue).
    // The first time a name is yielded, it will be Some(name), and if
    // there are more values with the same name, the next yield will be
    // None.

    let mut prev_entry: Option<hyper::header::OccupiedEntry<_>> = None;
    for (key, value) in src {
        match key {
            Some(key) => match dst.entry(key) {
                hyper::header::Entry::Occupied(mut e) => {
                    e.insert(value);
                    prev_entry = Some(e);
                }
                hyper::header::Entry::Vacant(e) => {
                    let e = e.insert_entry(value);
                    prev_entry = Some(e);
                }
            },
            None => match prev_entry {
                Some(ref mut entry) => {
                    entry.append(value);
                }
                None => unreachable!("HeaderMap::into_iter yielded None first"),
            },
        }
    }
}
