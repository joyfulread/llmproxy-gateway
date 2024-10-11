use async_openai_types::types::ImageDetail;
use data_url::DataUrl;
use imagesize::ImageType;
use std::{
    io::{BufRead, BufReader},
    num::NonZeroU32,
};

use crate::utils::{LimitedReader, ReadSeekWrapper};

const HIGH_RES_SQUARE: u32 = 2048;
const MAGIC_SIZE: u32 = 768;
const LOW_RES_SQUARE: u32 = 512;
const TILE_SIZE: u32 = 512;

/// These are models that support.
pub const MODEL_TO_IMAGE_PRICING_PARAM: &[(&str, PricingParams)] = &[
    ("gpt-4o-mini", GPT_4O_MINI_PRICING_PARAMS),
    ("gpt-4o", GPT_4O_PRICING_PARAMS),
];

pub struct PricingParams {
    base_tokens: u32,
    tile_tokens: u32,
}

pub const GPT_4O_PRICING_PARAMS: PricingParams = PricingParams {
    base_tokens: 85,
    tile_tokens: 170,
};

pub const GPT_4O_MINI_PRICING_PARAMS: PricingParams = PricingParams {
    base_tokens: 2833,
    tile_tokens: 5667,
};

/// Used to compute image token cost.
#[derive(Debug)]
pub struct ImagePricingInfo {
    is_low_detail: bool,
    tiles_width: u32,
    tiles_height: u32,
}

impl ImagePricingInfo {
    pub fn from_data_url(
        data_url: DataUrl<'_>,
        detail: &Option<ImageDetail>,
    ) -> Result<Self, &'static str> {
        let (original_width, original_height) = image_size_from_data_url(data_url)?;
        Self::from_original_size(original_width, original_height, detail)
    }

    pub fn from_reader<R: std::io::Read>(
        reader: R,
        read_size_limit: usize,
        detail: &Option<ImageDetail>,
    ) -> Result<Self, &'static str> {
        let (original_width, original_height) = image_size_from_reader(reader, read_size_limit)?;
        Self::from_original_size(original_width, original_height, detail)
    }

    fn from_original_size(
        original_width: NonZeroU32,
        original_height: NonZeroU32,
        detail: &Option<ImageDetail>,
    ) -> Result<Self, &'static str> {
        let is_low_detail = is_low_detail(original_width, original_height, detail);

        let (tiles_width, tiles_height) =
            openai_image_tiles(original_width, original_height, is_low_detail);

        Ok(ImagePricingInfo {
            is_low_detail,
            tiles_width,
            tiles_height,
        })
    }

    pub fn compute_token(&self, pricing: &PricingParams) -> u32 {
        if self.is_low_detail {
            return pricing.base_tokens;
        }
        pricing.base_tokens + pricing.tile_tokens * self.tiles_width * self.tiles_height
    }
}

fn image_size_from_data_url(data: DataUrl<'_>) -> Result<(NonZeroU32, NonZeroU32), &'static str> {
    let mime_type = data.mime_type();
    if mime_type.type_ != mime::IMAGE.as_str() {
        return Err("expect `image` mime type");
    }
    let Ok((bytes, _)) = data.decode_to_vec() else {
        return Err("failed to decode base64 image data");
    };
    if !matches!(mime_type.subtype.as_str(), "jpeg" | "png" | "gif" | "webp") {
        return Err("invalid mime type, only support `jpeg`, `png`, `gif`, and `webp`");
    };
    image_size_from_blob(&bytes)
}

fn image_size_from_blob(bytes: &[u8]) -> Result<(NonZeroU32, NonZeroU32), &'static str> {
    let Ok(image_type) = imagesize::image_type(bytes) else {
        return Err("corrupt image data");
    };
    if !matches!(
        image_type,
        ImageType::Jpeg | ImageType::Png | ImageType::Gif | ImageType::Webp,
    ) {
        return Err("unsupported image type, only support `jpeg`, `png`, `gif`, and `webp`");
    }
    let Ok(image_size) = imagesize::blob_size(bytes) else {
        return Err("corrupt image data");
    };
    let Ok(width) = NonZeroU32::try_from(image_size.width as u32) else {
        return Err("bad image zero width");
    };
    let Ok(height) = NonZeroU32::try_from(image_size.height as u32) else {
        return Err("bad image zero height");
    };
    Ok((width, height))
}

fn image_size_from_reader<R: std::io::Read>(
    reader: R,
    read_size_limit: usize,
) -> Result<(NonZeroU32, NonZeroU32), &'static str> {
    const IMAGE_HEADER_SIZE: usize = 12;
    let mut seeker = ReadSeekWrapper::new(LimitedReader::new(reader, read_size_limit));
    seeker
        .ensure_buffered_up_to(IMAGE_HEADER_SIZE)
        .map_err(|_| "failed to read image header")?;
    let mut reader = BufReader::new(seeker);
    let bytes = reader.fill_buf().map_err(|_| "failed to read image data")?;
    let Ok(image_type) = imagesize::image_type(bytes) else {
        return Err("corrupt image data");
    };
    if !matches!(
        image_type,
        ImageType::Jpeg | ImageType::Png | ImageType::Gif | ImageType::Webp,
    ) {
        return Err("unsupported image type, only support `jpeg`, `png`, `gif`, and `webp`");
    }
    let Ok(image_size) = imagesize::reader_size(reader) else {
        return Err("image unsupported format");
    };
    let Ok(width) = NonZeroU32::try_from(image_size.width as u32) else {
        return Err("bad image zero width");
    };
    let Ok(height) = NonZeroU32::try_from(image_size.height as u32) else {
        return Err("bad image zero height");
    };
    Ok((width, height))
}

/// https://platform.openai.com/docs/guides/vision.
fn openai_image_tiles(width: NonZeroU32, height: NonZeroU32, is_low_detail: bool) -> (u32, u32) {
    let (mut w, mut h) = (width.get(), height.get());
    let square_size = if is_low_detail {
        LOW_RES_SQUARE
    } else {
        HIGH_RES_SQUARE
    };

    fit_into_square((&mut w, &mut h), square_size);
    short_side_fit_768((&mut w, &mut h));

    let tiles_width = (w as f32 / TILE_SIZE as f32).ceil() as u32;
    let tiles_height = (h as f32 / TILE_SIZE as f32).ceil() as u32;

    (tiles_width, tiles_height)
}

fn is_low_detail(width: NonZeroU32, height: NonZeroU32, detail: &Option<ImageDetail>) -> bool {
    match detail {
        Some(ImageDetail::High) => false,
        Some(ImageDetail::Low) => true,
        Some(ImageDetail::Auto) | None => {
            width.get() <= LOW_RES_SQUARE && height.get() <= LOW_RES_SQUARE
        }
    }
}

/// Fit the image into a square.
fn fit_into_square((w, h): (&mut u32, &mut u32), square_size: u32) {
    if *w == 0 || *h == 0 {
        return;
    }
    let aspect_ratio = *w as f32 / *h as f32;

    if aspect_ratio > 1.0 {
        if *w > square_size {
            *w = square_size;
            *h = (square_size as f32 / aspect_ratio).round() as u32;
        }
    } else if *h > square_size {
        *h = square_size;
        *w = (square_size as f32 * aspect_ratio).round() as u32;
    }
}

/// long side <= square size, short side <= 768
fn short_side_fit_768((w, h): (&mut u32, &mut u32)) {
    if *w > MAGIC_SIZE && *h > MAGIC_SIZE {
        let aspect_ratio = *w as f32 / *h as f32;
        if aspect_ratio > 1.0 {
            *h = MAGIC_SIZE;
            *w = (MAGIC_SIZE as f32 * aspect_ratio).round() as u32;
        } else {
            *w = MAGIC_SIZE;
            *h = (MAGIC_SIZE as f32 / aspect_ratio).round() as u32;
        }
    }
}

#[cfg(test)]
mod test_pricing {
    use std::num::NonZeroU32;

    use super::ImageDetail;

    const GPT_4O_TEST_CASES: [(u32, u32, Option<ImageDetail>, u32); 16] = [
        (128, 128, None, 85),
        (128, 128, Some(ImageDetail::Auto), 85),
        (128, 128, Some(ImageDetail::High), 255),
        (512, 512, None, 85),
        (512, 512, Some(ImageDetail::Auto), 85),
        (512, 512, Some(ImageDetail::High), 255),
        (612, 134, None, 425),
        (612, 134, Some(ImageDetail::Auto), 425),
        (612, 134, Some(ImageDetail::High), 425),
        (767, 767, Some(ImageDetail::Low), 85),
        (767, 767, Some(ImageDetail::High), 765),
        (900, 767, Some(ImageDetail::High), 765),
        (900, 900, Some(ImageDetail::High), 765),
        (3000, 1200, Some(ImageDetail::High), 1445),
        (3000, 5000, Some(ImageDetail::High), 1105),
        (4096, 8192, Some(ImageDetail::Low), 85),
    ];

    const GPT_4O_MINI_TEST_CASES: [(u32, u32, Option<ImageDetail>, u32); 16] = [
        (128, 128, None, 2833),
        (128, 128, Some(ImageDetail::Auto), 2833),
        (128, 128, Some(ImageDetail::High), 8500),
        (512, 512, None, 2833),
        (512, 512, Some(ImageDetail::Auto), 2833),
        (512, 512, Some(ImageDetail::High), 8500),
        (612, 134, None, 14167),
        (612, 134, Some(ImageDetail::Auto), 14167),
        (612, 134, Some(ImageDetail::High), 14167),
        (767, 767, Some(ImageDetail::Low), 2833),
        (767, 767, Some(ImageDetail::High), 25501),
        (900, 767, Some(ImageDetail::High), 25501),
        (900, 900, Some(ImageDetail::High), 25501),
        (3000, 1200, Some(ImageDetail::High), 48169),
        (3000, 5000, Some(ImageDetail::High), 36835),
        (4096, 8192, Some(ImageDetail::Low), 2833),
    ];

    #[test]
    fn test_gpt4o_pricing() {
        for (width, height, detail, expected) in GPT_4O_TEST_CASES.iter() {
            let width = NonZeroU32::try_from(*width).unwrap();
            let height = NonZeroU32::try_from(*height).unwrap();
            let is_low_detail = super::is_low_detail(width, height, detail);
            let (tiles_width, tiles_height) =
                super::openai_image_tiles(width, height, is_low_detail);

            let info = super::ImagePricingInfo {
                is_low_detail,
                tiles_width,
                tiles_height,
            };

            assert_eq!(info.compute_token(&super::GPT_4O_PRICING_PARAMS), *expected);
        }
    }

    #[test]
    fn test_gpt4o_mini_pricing() {
        for (width, height, detail, expected) in GPT_4O_MINI_TEST_CASES.iter() {
            let width = NonZeroU32::try_from(*width).unwrap();
            let height = NonZeroU32::try_from(*height).unwrap();
            let is_low_detail = super::is_low_detail(width, height, detail);
            let (tiles_width, tiles_height) =
                super::openai_image_tiles(width, height, is_low_detail);

            let info = super::ImagePricingInfo {
                is_low_detail,
                tiles_width,
                tiles_height,
            };

            assert_eq!(
                info.compute_token(&super::GPT_4O_MINI_PRICING_PARAMS),
                *expected
            );
        }
    }
}
