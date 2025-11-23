use std::fmt::Write as _;

use md5::{
    digest::{Digest as _, FixedOutput, Output},
    Md5,
};

use crate::notification::IntOrStr;

#[inline]
pub(crate) fn sign_sorted_kv<'a, I: Iterator<Item = (&'a str, IntOrStr<'a>)>>(
    sorted_kv: I,
    key: &str,
) -> Output<Md5> {
    let mut data = String::new();
    for (k, v) in sorted_kv {
        match v {
            IntOrStr::Int(v) => {
                let _ = write!(&mut data, "{}={}&", k, v);
            }
            IntOrStr::Str(v) => {
                if !v.is_empty() {
                    let _ = write!(&mut data, "{}={}&", k, v);
                }
            }
        };
    }
    let _ = write!(&mut data, "key={}", key);
    let mut md5 = Md5::new();
    md5.update(data);
    md5.finalize_fixed()
}

#[inline]
pub(crate) fn are_equivalent(hex_str: &str, byte_array: &[u8]) -> Result<bool, &'static str> {
    let num_bytes = hex_str.len();

    // Check if the hex string length is valid
    if !num_bytes.is_multiple_of(2) {
        return Err("Invalid hex string length");
    }

    // Ensure lengths match: each pair of hex digits is one byte
    if num_bytes / 2 != byte_array.len() {
        return Ok(false);
    }

    // Compare each byte from the hex string to the corresponding byte in the array
    for (i, hex_chunk) in hex_str.as_bytes().chunks(2).enumerate() {
        let hex_byte = match hex_pair_to_byte(hex_chunk) {
            Some(byte) => byte,
            None => return Err("Invalid hex character"),
        };

        if byte_array[i] != hex_byte {
            return Ok(false);
        }
    }

    Ok(true)
}

#[inline]
fn hex_pair_to_byte(hex_chunk: &[u8]) -> Option<u8> {
    if hex_chunk.len() != 2 {
        return None;
    }

    let high_nibble = from_hex_digit(hex_chunk[0])?;
    let low_nibble = from_hex_digit(hex_chunk[1])?;

    Some(high_nibble << 4 | low_nibble)
}

#[inline]
fn from_hex_digit(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        b'A'..=b'F' => Some(digit - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_hex_and_byte_array_equal() {
        let hex_str = "4e6f6465";
        let byte_array = b"Node";
        assert_eq!(are_equivalent(hex_str, byte_array), Ok(true));
    }

    #[test]
    fn test_valid_hex_and_byte_array_not_equal() {
        let hex_str = "4e6f6465";
        let byte_array = b"Code";
        assert_eq!(are_equivalent(hex_str, byte_array), Ok(false));
    }

    #[test]
    fn test_invalid_hex_string_length() {
        let hex_str = "4e6f6"; // odd length
        let byte_array = b"Node";
        assert_eq!(
            are_equivalent(hex_str, byte_array),
            Err("Invalid hex string length")
        );
    }

    #[test]
    fn test_invalid_hex_characters() {
        let hex_str = "4G6f6465"; // 'G' is not a valid hex character
        let byte_array = b"Node";
        assert_eq!(
            are_equivalent(hex_str, byte_array),
            Err("Invalid hex character")
        );
    }

    #[test]
    fn test_mismatched_length() {
        let hex_str = "4e6f64"; // 3 bytes
        let byte_array = b"No"; // 2 bytes
        assert_eq!(are_equivalent(hex_str, byte_array), Ok(false));
    }
}
