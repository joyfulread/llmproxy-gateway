use base64::{
    prelude::{BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD},
    Engine,
};
use rand::Rng;
use ring::hmac::HMAC_SHA256;
use serde::Serialize;

use crate::{RandBytes, SECRET_LEN};

pub struct HMACKey(ring::hmac::Key);

pub struct ApiKey {
    pub key: RandBytes,
    pub user_id: u32,
    pub is_sub_key: bool,
    pub full_key: String,
}

#[derive(Clone, Serialize)]
pub struct ApiKeyInfo {
    pub key: RandBytes,
    pub user_id: u32,
    pub is_sub_key: bool,
}

const PRIVATE_KEY_LEN: usize = 64;
const U32_BYTES: usize = u32::BITS as usize / 8;
const IS_SUB_KEY_SHIFT: u8 = 0;
const IS_SUB_KEY: u8 = 1 << IS_SUB_KEY_SHIFT;

// API KEY STRUCTRE
// [0  ..4] [ 4] [5..32]
// |user_id|meta|key-id|

#[inline]
pub fn is_sub_key(key: &RandBytes) -> bool {
    (key[U32_BYTES] & IS_SUB_KEY) != 0
}

impl HMACKey {
    pub fn from_base64(base64: &str) -> Result<Self, &'static str> {
        let mut key = [0u8; PRIVATE_KEY_LEN];
        let decoded_length = BASE64_STANDARD
            .decode_slice(base64, &mut key)
            .map_err(|_| "error decoding base64 key")?;
        if decoded_length != PRIVATE_KEY_LEN {
            return Err("decoded key is not 64 bytes");
        }
        Ok(Self(ring::hmac::Key::new(HMAC_SHA256, &key)))
    }

    pub fn new_main_api_key<R: Rng>(&self, user_id: u32, rng: &mut R) -> ApiKey {
        self.new_api_key::<false, _>(user_id, rng)
    }

    pub fn new_sub_api_key<R: Rng>(&self, user_id: u32, rng: &mut R) -> ApiKey {
        self.new_api_key::<true, _>(user_id, rng)
    }

    pub fn verify_without_check_user(&self, full_key: &str) -> Result<ApiKeyInfo, &'static str> {
        let (key, sign) = Self::split_key_sign(full_key)?;
        self.verify_sign(&key, &sign)?;
        let user_id = Self::read_user_id(&key);
        let is_sub_key = is_sub_key(&key);
        Ok(ApiKeyInfo {
            key,
            user_id,
            is_sub_key,
        })
    }

    /// This not only verifies the signature, but also verifies that
    /// the api key belongs to a certain user id.
    pub fn verify(&self, user_id: u32, full_key: &str) -> Result<ApiKeyInfo, &'static str> {
        let key = self.verify_without_check_user(full_key)?;
        if key.user_id != user_id {
            return Err("Api key does not belong to user");
        }
        Ok(key)
    }

    #[inline(always)]
    fn new_api_key<const SUB_KEY: bool, R: Rng>(&self, user_id: u32, rng: &mut R) -> ApiKey {
        let mut rand_bytes = [0u8; SECRET_LEN];
        Self::write_user_id(&mut rand_bytes, user_id);
        Self::write_is_sub_key(&mut rand_bytes, SUB_KEY);
        Self::write_rand_bytes(&mut rand_bytes, rng);
        let sign: RandBytes = self.sign(&rand_bytes);
        let full_key = Self::full_string_key(&rand_bytes, &sign);
        ApiKey {
            key: rand_bytes,
            user_id,
            is_sub_key: SUB_KEY,
            full_key,
        }
    }

    fn write_user_id(rand_bytes: &mut RandBytes, user_id: u32) {
        let user_id_be = user_id.to_be_bytes();
        rand_bytes[..U32_BYTES].copy_from_slice(&user_id_be[..U32_BYTES]);
    }

    fn write_is_sub_key(rand_bytes: &mut RandBytes, is_sub_key: bool) {
        rand_bytes[U32_BYTES] |= (is_sub_key as u8) << IS_SUB_KEY_SHIFT;
    }

    fn write_rand_bytes<R: Rng>(rand_bytes: &mut RandBytes, rng: &mut R) {
        rng.fill(&mut rand_bytes[U32_BYTES + 1..]);
    }

    fn sign(&self, rand_bytes: &RandBytes) -> RandBytes {
        ring::hmac::sign(&self.0, rand_bytes)
            .as_ref()
            .try_into()
            .expect("expect 32 bytes signature")
    }

    fn read_user_id(key: &RandBytes) -> u32 {
        u32::from_be_bytes([key[0], key[1], key[2], key[3]])
    }

    fn split_key_sign(full_key: &str) -> Result<(RandBytes, RandBytes), &'static str> {
        let Some((key, sign)) = full_key.split_once('.') else {
            return Err("invalid full key, missing `.`");
        };
        let key = Self::bytes_32_from_base64(key)?;
        let sign = Self::bytes_32_from_base64(sign)?;
        Ok((key, sign))
    }

    fn verify_sign(&self, key: &RandBytes, sign: &RandBytes) -> Result<(), &'static str> {
        let verify_sign: RandBytes = self.sign(key);
        if &verify_sign != sign {
            Err("signature not match")
        } else {
            Ok(())
        }
    }

    #[inline]
    fn bytes_32_from_base64(base64: &str) -> Result<RandBytes, &'static str> {
        let mut bytes = [0u8; SECRET_LEN];
        let decoded_length = BASE64_URL_SAFE_NO_PAD
            .decode_slice(base64, &mut bytes)
            .map_err(|_| "error decoding base64 key")?;
        if decoded_length != SECRET_LEN {
            return Err("decoded key is not 32 bytes");
        }
        Ok(bytes)
    }

    #[inline]
    fn full_string_key(key: &RandBytes, sign: &RandBytes) -> String {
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
        for _ in 0..1000 {
            let base64_key = gen_random_base64_key();
            let key = HMACKey::from_base64(&base64_key).unwrap();
            let mut rng = rand::thread_rng();
            let is_sub_key = rng.gen();
            let user_id: u32 = rng.gen();
            let api_key = if is_sub_key {
                key.new_sub_api_key(user_id, &mut rng)
            } else {
                key.new_main_api_key(user_id, &mut rng)
            };
            let full_key = api_key.full_key.clone();
            assert_eq!(full_key.len(), 87);
            let api_key = key.verify(user_id, &full_key).unwrap();
            assert_eq!(api_key.is_sub_key, is_sub_key);
            assert_eq!(api_key.user_id, user_id);
        }
    }
}
