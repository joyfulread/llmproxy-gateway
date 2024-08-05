use base64::prelude::*;
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{collections::HashSet, path::Path, sync::LazyLock};

const ALGO: Algorithm = Algorithm::EdDSA;
static VALIDATION: LazyLock<Validation> = LazyLock::new(|| {
    let mut val = Validation::new(ALGO);
    // 10 seconds leeway
    val.leeway = 10;
    // no required fields for performance
    val.required_spec_claims = HashSet::with_capacity(0);
    val
});
static HEADER: LazyLock<Header> = LazyLock::new(|| Header::new(ALGO));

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

/// Load a jwt public key from a file.
pub fn load_decoding_key<P: AsRef<Path>>(path: P) -> Result<DecodingKey, String> {
    let key = std::fs::read(path.as_ref()).map_err(|e| {
        format!(
            "error reading jwt public key from `{}`: {}",
            path.as_ref().display(),
            e
        )
    })?;
    let key = DecodingKey::from_ed_pem(&key).map_err(|e| {
        format!(
            "error decoding jwt public key from `{}`: {}",
            path.as_ref().display(),
            e
        )
    })?;
    Ok(key)
}

/// Load a jwt private key from a file.
pub fn load_encoding_key<P: AsRef<Path>>(path: P) -> Result<EncodingKey, String> {
    let key = std::fs::read(path.as_ref()).map_err(|e| {
        format!(
            "error reading jwt public key from `{}`: {}",
            path.as_ref().display(),
            e
        )
    })?;
    let key = EncodingKey::from_ed_pem(&key).map_err(|e| {
        format!(
            "error decoding jwt public key from `{}`: {}",
            path.as_ref().display(),
            e
        )
    })?;
    Ok(key)
}

/// Verify a jwt token, returns the claim and the playload string.
pub fn decode_claims<'a, T: DeserializeOwned>(
    token: &'a str,
    key: &DecodingKey,
) -> Option<(T, &'a str)> {
    let Ok(claims) = decode::<T>(token, key, &VALIDATION) else {
        return None;
    };
    let mut iter = token.splitn(3, '.');
    if let (Some(_), Some(payload), Some(_)) = (iter.next(), iter.next(), iter.next()) {
        Some((claims.claims, payload))
    } else {
        unreachable!("verified token should have the right format")
    }
}

/// Decode the payload of a jwt (no verification).
pub fn decode_payload<T: DeserializeOwned>(payload: &str) -> Result<T, String> {
    let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .map_err(|e| format!("base64 decode error: {e}"))?;
    serde_json::from_slice(&payload).map_err(|e| format!("json decode error: {e}"))
}

/// Encode a jwt token.
pub fn encode_claims<T: Serialize>(
    claims: &T,
    key: &EncodingKey,
) -> jsonwebtoken::errors::Result<String> {
    encode(&HEADER, claims, key)
}
