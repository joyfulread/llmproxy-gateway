use std::io::Read;

use async_openai::types::ImageDetail;
use reqwest::{blocking::Client, Url};

use super::image::ImagePricingInfo;

// TODO: optimize with dynamic reading with limit.
const IMAGE_SIZE_LIMIT: usize = 16 * 1024;

/// WARNING: BLOCKING!!!!
pub fn remote_image_size(
    client: &Client,
    url: Url,
    detail: &Option<ImageDetail>,
) -> Result<ImagePricingInfo, &'static str> {
    let Some(bytes) = get_limited(client, url) else {
        return Err("error requesting image url");
    };
    ImagePricingInfo::from_image_header(&bytes, detail)
}

/// WARNING: BLOCKING!!!!
/// Get `IMAGE_SIZE_LIMIT` bytes of a request.
/// Return None on error.
fn get_limited(client: &Client, url: Url) -> Option<Vec<u8>> {
    let Ok(mut response) = client.get(url).send() else {
        return None;
    };
    if !response.status().is_success() {
        return None;
    }
    let mut buf = [0u8; 8 * 1024];
    let mut body = Vec::with_capacity(IMAGE_SIZE_LIMIT);
    loop {
        let Ok(read) = response.read(&mut buf) else {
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
    use async_openai::types::ImageDetail;
    use reqwest::Url;

    use crate::BLOCKING_CLIENT;

    #[test]
    fn test_get_image_size() {
        const TEST_URL: &str = "https://fastly.picsum.photos/id/599/1000/1000.jpg?hmac=q-IEsdqW3riuDmeBSGNA-3ApCilkVOmojxttuOxiAKo";
        let info = remote_image_size(
            &BLOCKING_CLIENT,
            Url::try_from(TEST_URL).unwrap(),
            &Some(ImageDetail::High),
        )
        .unwrap();
        println!("info {:?}", info);
    }
}
