use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{path::Path, sync::LazyLock};

const ALGO: Algorithm = Algorithm::EdDSA;
static VALIDATION: LazyLock<Validation> = LazyLock::new(|| Validation::new(ALGO));
static HEADER: LazyLock<Header> = LazyLock::new(|| Header::new(ALGO));

/// User id claims.
#[derive(Serialize, Deserialize, Hash)]
#[allow(dead_code)]
pub struct UserIdClaims {
    /// subject.
    pub sub: u64,
    pub exp: u64,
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

/// Decode a jwt token.
pub fn decode_claims<T: DeserializeOwned>(token: &str, key: &DecodingKey) -> Option<T> {
    decode(token, key, &VALIDATION).ok().map(|data| data.claims)
}

/// Encode a jwt token.
pub fn encode_claims<T: Serialize>(
    claims: &T,
    key: &EncodingKey,
) -> jsonwebtoken::errors::Result<String> {
    encode(&HEADER, claims, key)
}
