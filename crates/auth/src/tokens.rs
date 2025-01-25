use base64::{prelude::BASE64_STANDARD, Engine as _};
use rand::Rng;
use serde::{Deserialize, Serialize};
pub const REFRESH_TOKEN_NAME: &str = "refresh_token";

pub const SECRET_LEN: usize = 32;
pub type RandBytes = [u8; SECRET_LEN];

pub trait Token {
    fn code_bytes(&self) -> &[u8];
}

impl Token for SigninChallengeToken {
    fn code_bytes(&self) -> &[u8] {
        self.ext.code.as_bytes()
    }
}

impl Token for RefreshToken {
    fn code_bytes(&self) -> &[u8] {
        self.ext.jti.as_bytes()
    }
}

/// General JWtClaims.
#[derive(Serialize, Deserialize, Hash)]
pub struct JWTClaims<Extension> {
    pub sub: u32,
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
    pub fn new(sub: u32, valid_for: u64) -> Self {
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
    pub fn new<R: Rng>(sub: u32, valid_for: u64, rng: &mut R) -> (Self, RandBytes) {
        let mut jti_bytes = [0u8; 32];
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
    pub fn new<R: Rng>(sub: u32, valid_for: u64, rng: &mut R) -> (Self, RandBytes) {
        let mut code_bytes = [0u8; 32];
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
