use auth::AccessToken;
use axum::{
    extract::{FromRequestParts, Request},
    http::{header::AUTHORIZATION, request::Parts, StatusCode},
    middleware::Next,
    response::{IntoResponse as _, Response},
};

#[derive(Clone, Copy)]
pub struct UserId(pub u64);

#[async_trait::async_trait]
impl<S> FromRequestParts<S> for UserId
where
    S: Send + Sync,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        match parts.extensions.get::<Self>().copied() {
            Some(user_id) => Ok(user_id),
            None => Err(StatusCode::UNAUTHORIZED),
        }
    }
}

/// Extracts the `sub` from AccessToken, and allow the extractor to read UserId.
pub async fn auth_middleware(mut request: Request, next: Next) -> Response {
    let Some(access_claim) = request
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|payload| auth::decode_payload::<AccessToken>(payload).ok())
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    request.extensions_mut().insert(UserId(access_claim.sub));
    let response = next.run(request).await;
    response
}
