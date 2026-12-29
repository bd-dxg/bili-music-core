use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageReader};

use crate::cover::{COVER_THUMB_SIZE, CoverError};

/// 解码后的缩略图像素。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedThumbnail {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// 将下载的封面原图解码、中心裁切缩放为 160×160，编码为 JPEG 并返回像素。
pub fn encode_thumbnail(image_bytes: &[u8]) -> Result<(Vec<u8>, DecodedThumbnail), CoverError> {
    let image = decode_bounded(image_bytes)?;
    let resized = image.resize_to_fill(COVER_THUMB_SIZE, COVER_THUMB_SIZE, FilterType::Triangle);
    let rgb = resized.to_rgb8();
    let mut jpeg = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut jpeg, 82);
    encoder
        .encode_image(&rgb)
        .map_err(|err| CoverError::Decode(err.to_string()))?;
    let rgba = resized.to_rgba8().into_raw();
    Ok((
        jpeg,
        DecodedThumbnail {
            width: COVER_THUMB_SIZE,
            height: COVER_THUMB_SIZE,
            rgba,
        },
    ))
}

/// 解码磁盘上的缩略图 JPEG 为 RGBA 像素。
pub fn decode_thumbnail(bytes: &[u8]) -> Result<DecodedThumbnail, CoverError> {
    let image = decode_bounded(bytes)?;
    let rgba = image.to_rgba8();
    let width = rgba.width();
    let height = rgba.height();
    Ok(DecodedThumbnail {
        width,
        height,
        rgba: rgba.into_raw(),
    })
}

fn decode_bounded(bytes: &[u8]) -> Result<DynamicImage, CoverError> {
    const MAX_DIMENSION: u32 = 8192;
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|err| CoverError::Decode(err.to_string()))?;
    let (width, height) = reader
        .into_dimensions()
        .map_err(|err| CoverError::Decode(err.to_string()))?;
    if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
        return Err(CoverError::Decode(format!(
            "封面尺寸异常: {width}x{height}"
        )));
    }
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|err| CoverError::Decode(err.to_string()))?;
    reader
        .decode()
        .map_err(|err| CoverError::Decode(err.to_string()))
}
