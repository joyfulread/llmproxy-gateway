use base64::{
    prelude::{BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD},
    Engine,
};
use rand::Rng;
use ring::hmac::HMAC_SHA256;

use crate::RandBytes;

pub struct HMACKey(ring::hmac::Key);

pub struct ApiKey {
    pub key: RandBytes,
    pub full_key: String,
}

const U32_BYTES: usize = u32::BITS as usize / 8;

impl HMACKey {
    pub fn from_base64(base64: &str) -> Result<Self, &'static str> {
        let mut key = [0; 64];
        let decoded_length = BASE64_STANDARD
            .decode_slice(base64, &mut key)
            .map_err(|_| "error decoding base64 key")?;
        if decoded_length != 64 {
            return Err("decoded key is not 64 bytes");
        }
        Ok(Self(ring::hmac::Key::new(HMAC_SHA256, &key)))
    }

    pub fn new_api_key<R: Rng>(&self, user_id: u32, rng: &mut R) -> ApiKey {
        let mut rand_bytes = [0u8; 32];
        let user_id_be = user_id.to_be_bytes();
        // the starting bytes are filled using user_id
        rand_bytes[..U32_BYTES].copy_from_slice(&user_id_be[..U32_BYTES]);
        // the ending bytes are filled with random bytes
        rng.fill(&mut rand_bytes[U32_BYTES..]);
        let sign: RandBytes = ring::hmac::sign(&self.0, &rand_bytes)
            .as_ref()
            .try_into()
            .expect("expect 32 bytes signature");
        let full_key = Self::full_key(&rand_bytes, &sign);
        ApiKey {
            key: rand_bytes,
            full_key,
        }
    }

    pub fn verify_without_check_user(&self, full_key: String) -> Result<ApiKey, &'static str> {
        let Some((key, sign)) = full_key.split_once('.') else {
            return Err("invalid full key, missing `.`");
        };
        let key = Self::bytes_32_from_base64(key)?;
        let sign = Self::bytes_32_from_base64(sign)?;
        let verify_sign: RandBytes = ring::hmac::sign(&self.0, &key)
            .as_ref()
            .try_into()
            .map_err(|_| "expect 32 bytes signature")?;
        if verify_sign != sign {
            return Err("signature not match");
        }
        Ok(ApiKey { key, full_key })
    }

    /// This not only verifies the signature, but also verifies that
    /// the api key belongs to a certain user id.
    pub fn verify(&self, user_id: u32, full_key: String) -> Result<ApiKey, &'static str> {
        let Some((key, sign)) = full_key.split_once('.') else {
            return Err("invalid full key, missing `.`");
        };
        let key = Self::bytes_32_from_base64(key)?;
        if key[..U32_BYTES] != user_id.to_be_bytes() {
            return Err("ApiKey does not belong to user");
        }
        let sign = Self::bytes_32_from_base64(sign)?;
        let verify_sign: RandBytes = ring::hmac::sign(&self.0, &key)
            .as_ref()
            .try_into()
            .map_err(|_| "expect 32 bytes signature")?;
        if verify_sign != sign {
            return Err("signature not match");
        }
        Ok(ApiKey { key, full_key })
    }

    #[inline]
    fn bytes_32_from_base64(base64: &str) -> Result<[u8; 32], &'static str> {
        let mut bytes = [0u8; 32];
        let decoded_length = BASE64_URL_SAFE_NO_PAD
            .decode_slice(base64, &mut bytes)
            .map_err(|_| "error decoding base64 key")?;
        if decoded_length != 32 {
            return Err("decoded key is not 32 bytes");
        }
        Ok(bytes)
    }

    #[inline]
    fn full_key(key: &RandBytes, sign: &RandBytes) -> String {
        let key = BASE64_URL_SAFE_NO_PAD.encode(key);
        let sign = BASE64_URL_SAFE_NO_PAD.encode(sign);
        format!("{}.{}", key, sign)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gen_random_base64_key() -> String {
        let mut rng = rand::thread_rng();
        let mut key = [0u8; 64];
        rng.fill(&mut key);
        BASE64_STANDARD.encode(key)
    }

    #[test]
    fn test_hmac_key() {
        let base64_key = gen_random_base64_key();
        let key = HMACKey::from_base64(&base64_key).unwrap();
        let mut rng = rand::thread_rng();
        let user_id: u32 = rng.gen();
        let api_key = key.new_api_key(user_id, &mut rng);
        let full_key = api_key.full_key.clone();
        assert_eq!(full_key.len(), 87);
        key.verify(user_id, full_key).unwrap();
    }
}
