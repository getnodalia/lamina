use super::*;

/// Largest pixmap side we render (vello_cpu uses u16 sizes).
pub const MAX_SIDE: u32 = 16_000;

/// A rendered image: premultiplied RGBA8.
#[derive(Clone, Debug, Default)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Image {
    /// Straight (unpremultiplied) RGBA.
    pub fn to_straight(&self) -> Vec<u8> {
        let mut out = self.pixels.clone();
        for px in out.as_chunks_mut::<4>().0 {
            let a = px.get(3).copied().unwrap_or(255) as u32;
            if a != 0 && a != 255 {
                for c in px.iter_mut().take(3) {
                    *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        out
    }
    /// One pixel as straight (unpremultiplied) RGBA; `None` outside the image.
    pub fn straight_at(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let i = (y as usize).checked_mul(self.width as usize)?.checked_add(x as usize)?.checked_mul(4)?;
        let [r, g, b, a] = <[u8; 4]>::try_from(self.pixels.get(i..i.checked_add(4)?)?).ok()?;
        if a == 0 || a == 255 {
            return Some([r, g, b, a]);
        }
        let unpremultiply = |c: u8| ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8;
        Some([unpremultiply(r), unpremultiply(g), unpremultiply(b), a])
    }
    pub fn to_png(&self) -> Vec<u8> {
        Self::encode_premultiplied_png(self.width, self.height, &self.pixels)
    }

    /// Encode tightly packed, premultiplied RGBA8 without taking ownership of the pixels.
    /// Like `to_png`, return an empty buffer on encoding failure.
    pub fn encode_premultiplied_png(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
        use nodalia_raster::encode::{Color, premultiplied_rgba8};
        premultiplied_rgba8(width, height, pixels, Color::Untagged).unwrap_or_else(|e| {
            log::error!("PNG encode: {e:?}");
            Vec::new()
        })
    }

    /// PNG of this image whose `pHYs` chunk says `dpi` dots per inch.
    ///
    /// Slide space is points, 72 per inch, so a render at `scale` pixels per point is
    /// [`dpi_for_scale`]`(scale)`. Without the chunk, Preview treats the pixels as 72 dpi and a
    /// Retina (2×) export opens at twice the slide's size.
    pub fn to_png_at(&self, dpi: f64) -> Vec<u8> {
        images::stamp_png_dpi(self.to_png(), dpi)
    }

    pub fn to_jpeg(&self, quality: u8) -> Vec<u8> {
        self.to_jpeg_at(quality, None)
    }

    /// JPEG of this image. `dpi` is stored as JFIF density in dots per inch when it is in range.
    pub fn to_jpeg_at(&self, quality: u8, dpi: Option<f64>) -> Vec<u8> {
        let (w, h) = (self.width, self.height);
        if w == 0 || h == 0 || w > u32::from(u16::MAX) || h > u32::from(u16::MAX) || u64::from(w) * u64::from(h) * 4 != self.pixels.len() as u64 {
            return Vec::new();
        }
        // Both JPEG writers ignore alpha. Borrow the render buffer unless
        // some colours actually need to be unpremultiplied.
        let straight;
        let pixels = if self.pixels.as_chunks::<4>().0.iter().any(|p| !matches!(p[3], 0 | 255)) {
            straight = self.to_straight();
            &straight
        } else {
            &self.pixels
        };
        jpeg::<image::Rgba<u8>>(pixels, w, h, quality, dpi.and_then(dpi_u16)).unwrap_or_default()
    }

    /// Encode straight RGB samples after a picture crop or reduction.
    pub fn encode_rgb_jpeg(rgb: &image::RgbImage, quality: u8) -> Option<Vec<u8>> {
        jpeg::<image::Rgb<u8>>(rgb.as_raw(), rgb.width(), rgb.height(), quality, None)
    }

    /// Pixel at (x, y) as straight RGBA.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = (y as usize * self.width as usize + x as usize) * 4;
        let p = self.pixels.get(i..i + 4).unwrap_or(&[0, 0, 0, 0]);
        let a = p.get(3).copied().unwrap_or(0) as u32;
        let un = |c: u8| (c as u32 * 255 + a / 2).checked_div(a).map(|v| v.min(255) as u8).unwrap_or(0);
        [un(p[0]), un(p[1]), un(p[2]), a as u8]
    }
}

/// Dots per inch for a slide drawn at `pixels_per_point`.
///
/// A point is 1/72 inch. The default picture export uses 2 pixels per point, which is 144 dpi:
/// the same pixels, at the slide's real size, on a Retina display.
pub fn dpi_for_scale(pixels_per_point: f64) -> f64 {
    if !pixels_per_point.is_finite() || pixels_per_point <= 0.0 {
        return 72.0;
    }
    (pixels_per_point * 72.0).clamp(1.0, 10_000.0)
}

fn dpi_u16(dpi: f64) -> Option<u16> {
    if !dpi.is_finite() || !(1.0..=f64::from(u16::MAX)).contains(&dpi) {
        return None;
    }
    Some(dpi.round() as u16)
}

/// Resolution a PNG (`pHYs`) or JPEG (JFIF) records, in whole dots per inch.
pub fn image_dpi(bytes: &[u8]) -> Option<(f64, f64)> {
    images::dpi(bytes)
}

// The optimized encoder keeps symbols for the whole picture. Count padded
// 8 × 8 units so even a one-pixel strip stays within the budget. At 4:4:4
// this caps the raw symbols at 192 MiB (three blocks of 64 u32s per unit).
const MAX_JPEG_UNITS: u64 = 262_144;

fn fits_jpeg_budget(w: u32, h: u32) -> bool {
    u64::from(w.div_ceil(8)) * u64::from(h.div_ceil(8)) <= MAX_JPEG_UNITS
}

fn jpeg<P: image::PixelWithColorType<Subpixel = u8>>(pixels: &[u8], w: u32, h: u32, quality: u8, dpi: Option<u16>) -> Option<Vec<u8>> {
    let quality = quality.clamp(1, 100);
    if !fits_jpeg_budget(w, h) {
        // Keep the streaming writer for unusually large slides and photographs.
        let img = image::ImageBuffer::<P, _>::from_raw(w, h, pixels)?;
        let mut out = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
        if let Some(d) = dpi {
            encoder.set_pixel_density(image::codecs::jpeg::PixelDensity::dpi(d));
        }
        encoder.encode_image(&img).ok()?;
        return Some(out);
    }

    // JFIF 1.02, dots per inch on both axes, no thumbnail. Without a
    // requested density the encoder supplies its own unitless header.
    let jfif = dpi.map(|d| {
        let [hi, lo] = d.to_be_bytes();
        (0xe0, vec![b'J', b'F', b'I', b'F', 0, 1, 2, 1, hi, lo, hi, lo, 0, 0])
    });
    nodalia_jpeg::encode_baseline(
        pixels,
        w as usize,
        h as usize,
        usize::from(P::CHANNEL_COUNT),
        quality,
        nodalia_jpeg::ChromaSubsampling::S444,
        jfif.as_slice(),
    )
    .inspect_err(|e| log::error!("JPEG encode: {e}"))
    .ok()
}

#[cfg(test)]
mod jpeg_tests {
    use super::{Image, fits_jpeg_budget, image_dpi};

    #[test]
    fn slide_jpeg_preserves_density_and_straight_colour_after_restart_markers() {
        let (w, h) = (33, 25);
        let img = Image { width: w, height: h, pixels: [48, 96, 24, 128].repeat((w * h) as usize) };
        let jpeg = img.to_jpeg_at(92, Some(299.8));
        assert_eq!(image_dpi(&jpeg), Some((300.0, 300.0)));
        let mut segments = nodalia_raster::jpeg::segments(&jpeg);
        assert!(segments.any(|(marker, _)| marker == 0xdd), "independent JPEG bands");
        let decoded = image::load_from_memory(&jpeg).unwrap().to_rgb8();
        assert_eq!(decoded.dimensions(), (w, h));
        for pixel in decoded.pixels() {
            for (actual, expected) in pixel.0.into_iter().zip([96, 191, 48]) {
                assert!(actual.abs_diff(expected) <= 3, "{pixel:?}");
            }
        }
        let rgb = image::RgbImage::from_pixel(w, h, image::Rgb([96, 191, 48]));
        assert_eq!(Image::encode_rgb_jpeg(&rgb, 92).unwrap(), img.to_jpeg_at(92, Some(f64::NAN)));
    }

    #[test]
    fn jpeg_uses_padded_blocks_and_rejects_mismatched_surfaces() {
        assert!(fits_jpeg_budget(4096, 4096));
        assert!(!fits_jpeg_budget(4097, 4096));
        assert!(!fits_jpeg_budget(65535, 257));
        assert!(!fits_jpeg_budget(u32::MAX, u32::MAX));
        for (width, height) in [(0, 1), (3, 1), (1, 3), (1, 1), (u32::MAX, u32::MAX)] {
            let img = Image { width, height, pixels: vec![255; 8] };
            assert!(img.to_jpeg(90).is_empty());
        }
    }
}
