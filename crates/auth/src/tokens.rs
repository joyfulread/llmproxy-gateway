use base64::{prelude::BASE64_STANDARD, Engine as _};
use rand::Rng;
use serde::{Deserialize, Serialize};
pub const REFRESH_TOKEN_NAME: &str = "refresh_token";

pub type RandBytes = [u8; 16];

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
pub type AccessToken = JWTClaims<AccessExt>;
#[derive(Serialize, Deserialize, Hash)]
pub struct AccessExt {}

impl AccessToken {
    pub fn new(sub: u64, valid_for: u64) -> Self {
        Self {
            sub,
            exp: jsonwebtoken::get_current_timestamp() + valid_for,
            ext: AccessExt {},
        }
    }
}

/// Refresh Token type.
pub type RefreshToken = JWTClaims<RefreshExt>;
#[derive(Serialize, Deserialize, Hash)]
pub struct RefreshExt {
    /// The unique identifier of the refresh token,
    /// for logging out.
    pub jti: String,
}

impl RefreshToken {
    pub fn new<R: Rng>(sub: u64, valid_for: u64, rng: &mut R) -> (Self, RandBytes) {
        let mut jti_bytes = [0u8; 16];
        rng.fill(&mut jti_bytes);
        let jti = BASE64_STANDARD.encode(jti_bytes);
        (
            Self {
                sub,
                exp: jsonwebtoken::get_current_timestamp() + valid_for,
                ext: RefreshExt { jti },
            },
            jti_bytes,
        )
    }
}

/// Sign in Challenge Token.
pub type SigninChallengeToken = JWTClaims<SigninChallengeExt>;
#[derive(Serialize, Deserialize, Hash)]
pub struct SigninChallengeExt {
    /// The unique identifier of the refresh token,
    /// for logging out.
    pub code: String,
}

impl SigninChallengeToken {
    pub fn new<R: Rng>(sub: u64, valid_for: u64, rng: &mut R) -> (Self, RandBytes) {
        let mut code_bytes = [0u8; 16];
        rng.fill(&mut code_bytes);
        let code = BASE64_STANDARD.encode(code_bytes);
        (
            Self {
                sub,
                exp: jsonwebtoken::get_current_timestamp() + valid_for,
                ext: SigninChallengeExt { code },
            },
            code_bytes,
        )
    }
}
