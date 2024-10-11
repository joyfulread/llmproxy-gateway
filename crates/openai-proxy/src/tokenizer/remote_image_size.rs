use std::{io::Read, time::Duration};

use super::{image::ImagePricingInfo, ImageDetail};

const IMAGE_SIZE_LIMIT: usize = 16 * 1024;

/// WARNING: BLOCKING!!!!
pub fn remote_image_size(
    url: &str,
    detail: &Option<ImageDetail>,
) -> Result<ImagePricingInfo, &'static str> {
    let Some(bytes) = get_limited(url) else {
        return Err("error requesting image url");
    };
    ImagePricingInfo::from_image_header(&bytes, detail)
}

/// WARNING: BLOCKING!!!!
/// Get `IMAGE_SIZE_LIMIT` bytes of a request.
/// Return None on error.
fn get_limited(url: &str) -> Option<Vec<u8>> {
    let Ok(response) = ureq::get(url).timeout(Duration::from_secs(5)).call() else {
        return None;
    };
    if !response.status() == 200 {
        return None;
    }
    let mut buf = [0u8; 8 * 1024];
    let mut body = Vec::with_capacity(IMAGE_SIZE_LIMIT);
    let mut reader = response.into_reader();
    loop {
        let Ok(read) = reader.read(&mut buf) else {
            return None;
        };
        if read == 0 || body.len() + read > IMAGE_SIZE_LIMIT {
            break;
        }
        body.extend_from_slice(&buf[..read]);
    }
    if !body.is_empty() {
        Some(body)
    } else {
        None
    }
}

#[cfg(test)]
mod test_image_size {
    use super::*;

    #[test]
    fn test_get_image_size() {
        const TEST_URL: &str = "https://fastly.picsum.photos/id/599/1000/1000.jpg?hmac=q-IEsdqW3riuDmeBSGNA-3ApCilkVOmojxttuOxiAKo";
        let info = remote_image_size(TEST_URL, &Some(ImageDetail::High)).unwrap();
        println!("info {:?}", info);
    }
}
