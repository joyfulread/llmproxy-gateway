use serde::{Deserialize, Serialize};
pub const REFRESH_TOKEN_NAME: &str = "refresh_token";

/// strip the bearer.
pub fn extract_bearer_jwt(header_value: &str) -> Option<&str> {
    header_value.split_once(' ').and_then(|(auth_type, token)| {
        const BEARER: &str = "bearer";
        if auth_type.to_lowercase() != BEARER {
            None
        } else {
            Some(token)
        }
    })
}

/// General JWtClaims.
#[derive(Serialize, Deserialize, Hash)]
pub struct JWTClaims<Extension> {
    pub sub: u64,
    pub exp: u64,
    #[serde(flatten)]
    pub ext: Extension,
}

/// The basic claim for verification.
pub type Claims = JWTClaims<NoExtension>;
#[derive(Serialize, Deserialize, Hash)]
pub struct NoExtension {}

/// Access Token type.
pub type AccessToken = JWTClaims<AccessExtension>;
#[derive(Serialize, Deserialize, Hash)]
pub struct AccessExtension {}

/// Refresh Token type.
pub type RefreshToken = JWTClaims<RefreshExtension>;
#[derive(Serialize, Deserialize, Hash)]
pub struct RefreshExtension {
    /// The unique identifier of the refresh token,
    /// for logging out.
    pub jti: String,
}
