//! Обложки: декодирование и уменьшение. Используется и окном, и сервером.

use image::{DynamicImage, ImageFormat};
use std::io::Cursor;
use std::path::Path;

pub const THUMB_W: u32 = 360;
pub const THUMB_H: u32 = 540;

/// Открыть картинку и вписать в рамку (пропорции сохраняются).
pub fn load_thumb(path: &Path) -> Option<DynamicImage> {
    let img = image::open(path).ok()?;
    Some(img.thumbnail(THUMB_W, THUMB_H))
}

/// Сжать в JPEG для телефона.
pub fn to_jpeg(img: &DynamicImage) -> Option<Vec<u8>> {
    let rgb = DynamicImage::ImageRgb8(img.to_rgb8());
    let mut buf: Vec<u8> = Vec::new();
    rgb.write_to(&mut Cursor::new(&mut buf), ImageFormat::Jpeg)
        .ok()?;
    Some(buf)
}
