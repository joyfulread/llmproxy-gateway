use std::sync::LazyLock;

use hyper::{
    body::Body,
    header::{AUTHORIZATION, CONTENT_TYPE},
    http::{request::Parts, HeaderValue},
    Method, Request, Version,
};
use mime::APPLICATION_JSON;

/// Default v1 API base url
pub const DEFAULT_CHAT_COMPLETION: &str = "https://api.openai.com/v1/chat/completions";
/// Organization header
pub const OPENAI_ORGANIZATION_HEADER: &str = "OpenAI-Organization";
/// Project header
pub const OPENAI_PROJECT_HEADER: &str = "OpenAI-Project";

/// Calls to the Assistants API require that you pass a Beta header
pub const OPENAI_BETA_HEADER: &str = "OpenAI-Beta";
pub const OPENAI_BETA_HEADER_VALUE: &str = "assistants=v2";

static CHAT_COMPLETION_REQ_PART: LazyLock<Parts> = LazyLock::new(|| {
    let (chat_completion_req_parts, _) = Request::builder()
        .version(Version::HTTP_2)
        .uri(DEFAULT_CHAT_COMPLETION)
        .method(Method::POST)
        .header(OPENAI_BETA_HEADER, OPENAI_BETA_HEADER_VALUE)
        .header(CONTENT_TYPE, APPLICATION_JSON.as_ref())
        .body(())
        .unwrap()
        .into_parts();
    chat_completion_req_parts
});

pub(crate) fn wrap_chat_completion_request_body<B: Body>(
    body: B,
    api_key: &str,
    org_id: Option<&str>,
    project_id: Option<&str>,
) -> Result<Request<B>, hyper::http::Error> {
    let mut parts = CHAT_COMPLETION_REQ_PART.clone();
    parts.headers.insert(
        AUTHORIZATION,
        HeaderValue::from_maybe_shared(format!("Bearer {api_key}"))?,
    );
    if let Some(org_id) = org_id {
        parts
            .headers
            .insert(OPENAI_ORGANIZATION_HEADER, HeaderValue::from_str(org_id)?);
    }
    if let Some(project_id) = project_id {
        parts
            .headers
            .insert(OPENAI_PROJECT_HEADER, HeaderValue::from_str(project_id)?);
    }
    Ok(Request::from_parts(parts, body))
}
