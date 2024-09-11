use encoding_rs::{Decoder, UTF_8};
use std::fmt::Debug;

pub struct Utf8StreamChecker {
    buf: [u8; 64],
    decoder: Decoder,
}

impl Utf8StreamChecker {
    pub fn new() -> Self {
        Self {
            buf: [0u8; 64],
            decoder: UTF_8.new_decoder(),
        }
    }

    pub fn check_new_bytes(&mut self, bytes: &[u8], last: bool) -> bool {
        let mut processed = 0;
        loop {
            let (result, read, _written) = self.decoder.decode_to_utf8_without_replacement(
                &bytes[processed..],
                &mut self.buf,
                last,
            );
            match result {
                encoding_rs::DecoderResult::InputEmpty => break true,
                encoding_rs::DecoderResult::Malformed(_, _) => break false,
                encoding_rs::DecoderResult::OutputFull => {
                    processed += read;
                }
            }
        }
    }
}

impl Debug for Utf8StreamChecker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Utf8StreamChecker")
    }
}
