//! QR-коды: матрица модулей для рисования в egui и PNG для печати.

use image::{DynamicImage, ImageBuffer, Luma};
use qrcode::{Color, EcLevel, QrCode};

pub struct Qr {
    pub size: usize,
    dark: Vec<bool>,
}

impl Qr {
    pub fn new(data: &str) -> Option<Qr> {
        let code = QrCode::with_error_correction_level(data.as_bytes(), EcLevel::M).ok()?;
        let size = code.width();
        let dark = code
            .to_colors()
            .into_iter()
            .map(|c| c == Color::Dark)
            .collect();
        Some(Qr { size, dark })
    }

    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        self.dark[y * self.size + x]
    }

    /// PNG для печати: `scale` пикселей на модуль, поля в 4 модуля.
    pub fn save_png(&self, path: &std::path::Path, scale: u32) -> Result<(), String> {
        let quiet = 4u32;
        let n = self.size as u32;
        let side = (n + quiet * 2) * scale;
        let img: ImageBuffer<Luma<u8>, Vec<u8>> = ImageBuffer::from_fn(side, side, |px, py| {
            let mx = px / scale;
            let my = py / scale;
            if mx >= quiet && my >= quiet && mx < quiet + n && my < quiet + n {
                if self.is_dark((mx - quiet) as usize, (my - quiet) as usize) {
                    return Luma([0u8]);
                }
            }
            Luma([255u8])
        });
        DynamicImage::ImageLuma8(img)
            .save(path)
            .map_err(|e| e.to_string())
    }
}
