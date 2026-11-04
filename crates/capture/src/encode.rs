//! Scaling and JPEG encoding of captured frames.

use anyhow::{Context, Result, anyhow};
use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{PixelType, ResizeAlg, ResizeOptions, Resizer};
use gui_ssh_geometry::{PixelRect, Size};
use jpeg_encoder::{ColorType, Encoder};

use crate::{Frame, PixelOrder};

/// Crops `crop` (frame pixels; whole frame if `None`) and resizes it to `out`.
/// Returns packed 4-byte pixels in the frame's [`PixelOrder`].
pub fn scale(frame: &Frame, crop: Option<PixelRect>, out: Size) -> Result<Vec<u8>> {
    let full = PixelRect { x: 0, y: 0, width: frame.size.width, height: frame.size.height };
    let crop = crop.unwrap_or(full);
    if crop == full && out == frame.size {
        return Ok(frame.pixels.clone());
    }
    let src = ImageRef::new(frame.size.width, frame.size.height, &frame.pixels, PixelType::U8x4)
        .context("frame buffer does not match its size")?;
    let mut dst = Image::new(out.width, out.height, PixelType::U8x4);
    let options = ResizeOptions::new()
        .crop(crop.x as f64, crop.y as f64, crop.width as f64, crop.height as f64)
        .resize_alg(ResizeAlg::Convolution(fast_image_resize::FilterType::Bilinear))
        .use_alpha(false);
    Resizer::new().resize(&src, &mut dst, &options).map_err(|e| anyhow!("resize: {e}"))?;
    Ok(dst.into_vec())
}

/// Encodes packed 4-byte pixels as a baseline JPEG.
pub fn encode_jpeg(pixels: &[u8], size: Size, order: PixelOrder, quality: u8) -> Result<Vec<u8>> {
    let width = u16::try_from(size.width).context("image too wide for JPEG")?;
    let height = u16::try_from(size.height).context("image too tall for JPEG")?;
    let color = match order {
        PixelOrder::Bgrx => ColorType::Bgra,
        PixelOrder::Rgbx => ColorType::Rgba,
    };
    let mut out = Vec::with_capacity(pixels.len() / 8);
    Encoder::new(&mut out, quality).encode(pixels, width, height, color).context("JPEG encode")?;
    Ok(out)
}

impl Frame {
    /// Crop + resize + encode in one step.
    pub fn jpeg(&self, crop: Option<PixelRect>, out: Size, quality: u8) -> Result<Vec<u8>> {
        encode_jpeg(&scale(self, crop, out)?, out, self.order, quality)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: u32, height: u32) -> Frame {
        // Left half blue, right half red (BGRx).
        let mut pixels = Vec::new();
        for _ in 0..height {
            for x in 0..width {
                pixels.extend_from_slice(if x < width / 2 { &[255, 0, 0, 0] } else { &[0, 0, 255, 0] });
            }
        }
        Frame { size: Size::new(width, height), order: PixelOrder::Bgrx, pixels, seq: 1 }
    }

    /// Width and height from the JPEG SOF0 marker.
    fn jpeg_size(jpeg: &[u8]) -> (u16, u16) {
        let i = jpeg.windows(2).position(|w| w == [0xFF, 0xC0]).expect("SOF0");
        (u16::from_be_bytes([jpeg[i + 7], jpeg[i + 8]]), u16::from_be_bytes([jpeg[i + 5], jpeg[i + 6]]))
    }

    #[test]
    fn downscaled_jpeg_has_requested_size() {
        let jpeg = frame(64, 32).jpeg(None, Size::new(32, 16), 80).unwrap();
        assert_eq!(&jpeg[..2], [0xFF, 0xD8]);
        assert_eq!(jpeg_size(&jpeg), (32, 16));
    }

    #[test]
    fn crop_keeps_only_the_region() {
        // Crop the right (red) half; every output pixel should be red.
        let f = frame(64, 32);
        let px = scale(&f, Some(PixelRect { x: 32, y: 0, width: 32, height: 32 }), Size::new(16, 16)).unwrap();
        assert!(px.chunks(4).all(|p| p[2] > 200 && p[0] < 50), "{:?}", &px[..8]);
    }
}
