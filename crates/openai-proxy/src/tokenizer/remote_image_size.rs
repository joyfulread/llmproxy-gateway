use std::{io::Read, time::Duration};

use super::{image::ImagePricingInfo, ImageDetail};

const READ_SIZE_LIMIT: usize = 16 * 1024;

/// WARNING: BLOCKING!!!!
pub fn remote_image_size(
    url: &str,
    detail: &Option<ImageDetail>,
) -> Result<ImagePricingInfo, &'static str> {
    let Some(reader) = get_reader(url) else {
        return Err("error requesting image url");
    };
    ImagePricingInfo::from_reader(reader, READ_SIZE_LIMIT, detail)
}

/// WARNING: BLOCKING!!!!
/// Get `IMAGE_SIZE_LIMIT` bytes of a request.
/// Return None on error.
fn get_reader(url: &str) -> Option<Box<dyn Read>> {
    let Ok(response) = ureq::get(url).timeout(Duration::from_secs(5)).call() else {
        return None;
    };
    if !response.status() == 200 {
        return None;
    }
    Some(response.into_reader())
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
