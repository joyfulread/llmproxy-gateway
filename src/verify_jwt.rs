use http::header::AUTHORIZATION;
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use pingora_proxy::Session;
use serde::de::DeserializeOwned;

/// Verifies a JWT token from the session and decodes it into the specified type.
///
/// This function retrieves the JWT token from the `Authorization` header of the session,
/// decodes it using the provided decoding key, and returns the claims if successful.
///
/// # Parameters
///
/// - `session`: The session containing the request headers.
/// - `decoding_key`: The key used to decode the JWT token.
///
/// # Returns
///
/// Returns an `Option<T>`, where `T` is the type that the claims are deserialized into.
/// If the token is missing or invalid, it returns `None`.
pub fn verify_jwt_token<T: DeserializeOwned>(
    session: &Session,
    decoding_key: &DecodingKey,
) -> Option<T> {
    let Some(Ok(token)) = session
        .req_header()
        .headers
        .get(AUTHORIZATION)
        .map(|value| value.to_str())
    else {
        return None;
    };
    jsonwebtoken::decode::<T>(token, decoding_key, &Validation::new(Algorithm::EdDSA))
        .ok()
        .map(|data| data.claims)
}
