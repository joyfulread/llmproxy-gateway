const REFRESH_PREFIX: [u8; 8] = *b"refresh:";
const SIGNIN_PREFIX: [u8; 8] = *b"sign-in:";

#[inline]
pub fn refresh_redis_key(sub: u64) -> [u8; 16] {
    let sub_bytes = sub.to_be_bytes();
    [
        REFRESH_PREFIX[0],
        REFRESH_PREFIX[1],
        REFRESH_PREFIX[2],
        REFRESH_PREFIX[3],
        REFRESH_PREFIX[4],
        REFRESH_PREFIX[5],
        REFRESH_PREFIX[6],
        REFRESH_PREFIX[7],
        sub_bytes[0],
        sub_bytes[1],
        sub_bytes[2],
        sub_bytes[3],
        sub_bytes[4],
        sub_bytes[5],
        sub_bytes[6],
        sub_bytes[7],
    ]
}

#[inline]
pub fn signin_redis_key(code: [u8; 32]) -> [u8; 40] {
    let mut key = [0u8; 40];
    key[0] = SIGNIN_PREFIX[0];
    key[1] = SIGNIN_PREFIX[1];
    key[2] = SIGNIN_PREFIX[2];
    key[3] = SIGNIN_PREFIX[3];
    key[4] = SIGNIN_PREFIX[4];
    key[5] = SIGNIN_PREFIX[5];
    key[6] = SIGNIN_PREFIX[6];
    key[7] = SIGNIN_PREFIX[7];
    key[8..].copy_from_slice(&code);
    key
}
