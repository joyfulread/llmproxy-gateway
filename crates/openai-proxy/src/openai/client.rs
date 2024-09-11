use std::marker::PhantomData;

use super::error::{map_deserialization_error, OpenAIError, WrappedError};
use async_openai::config::Config;
use http_body_util::BodyExt as _;
use hyper::{
    body::{Body, Incoming},
    header::{self, HeaderValue},
    HeaderMap, Method, Request, Response, Version,
};
use mime::APPLICATION_JSON;
use quic_proxy::HttpClient;
use url::Url;

/// Client is a container for config, and http_client
/// used to make API calls.
pub struct Client<B, H: HttpClient<B>, C: Config> {
    http_client: H,
    config: C,
    body: PhantomData<B>,
}

impl<B, H: HttpClient<B>, C: Config> Client<B, H, C>
where
    B: Body + Send + 'static + Unpin + Default,
{
    pub fn new(http_client: H, config: C) -> Self {
        Self {
            http_client,
            config,
            body: Default::default(),
        }
    }

    pub async fn send_request(
        &self,
        method: Method,
        path: &str,
        request: B,
    ) -> Result<Response<Incoming>, OpenAIError>
    where
        B: Body,
    {
        let client = &self.http_client;
        let req = request_maker(method, request, path, &self.config)?;
        let response = client.request(req).await.map_err(OpenAIError::Request)?;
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

fn request_maker<C: Config, B: Body>(
    method: Method,
    body: B,
    path: &str,
    config: &C,
) -> Result<Request<B>, OpenAIError> {
    let mut req = Request::new(body);
    *req.method_mut() = method;
    *req.version_mut() = Version::HTTP_2;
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
    req.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(APPLICATION_JSON.as_ref()),
    );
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
