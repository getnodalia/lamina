//! Picture Format ▸ Artistic Effects: a picture redrawn as a pencil sketch, blurred, grainy…
//!
//! The effect is applied to the pixels and the result becomes the picture, as PowerPoint does;
//! the original is kept (`PictureFill::artistic`) so the effect can be changed or removed, and
//! both are saved (`a14:imgLayer`). The effects approximate PowerPoint's look.

use image::{GrayImage, Rgba, RgbaImage};
use lamina_model::ShapeKind;
use lamina_model::style::Artistic;
use nodalia_raster::{blur::gaussian8, encode::Layout};
use serde_json::{Value, json};

use super::{CommandSpec, NO_ID_SPACE, bad, cmd, has_selection, str_param, targets};
use crate::{Result, Session};

/// The effects offered: `a14` element name and label.
pub const EFFECTS: &[(&str, &str)] = &[
    ("artisticBlur", "Blur"),
    ("artisticPencilGrayscale", "Pencil Grayscale"),
    ("artisticLineDrawing", "Line Drawing"),
    ("artisticFilmGrain", "Film Grain"),
    ("artisticCutout", "Cutout"),
    ("artisticGlowEdges", "Glow Edges"),
    ("artisticPhotocopy", "Photocopy"),
];

pub fn specs() -> Vec<CommandSpec> {
    vec![cmd!(
        "picture.artisticEffect",
        "Artistic Effects",
        ["Picture Format", "Adjust"],
        None,
        "{effect: none|artisticBlur|artisticPencilGrayscale|artisticLineDrawing|artisticFilmGrain|artisticCutout|artisticGlowEdges|artisticPhotocopy, ids?}",
        has_selection,
        artistic_effect
    )]
}

/// Largest side processed; bigger pictures are scaled down first.
const MAX_SIDE: u32 = 3000;

fn luma(p: &Rgba<u8>) -> f32 {
    0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32
}

fn gray(img: &RgbaImage) -> GrayImage {
    GrayImage::from_fn(img.width(), img.height(), |x, y| image::Luma([luma(img.get_pixel(x, y)).round().clamp(0.0, 255.0) as u8]))
}

/// Sobel edge strength, 0–255.
fn edges(g: &GrayImage) -> GrayImage {
    let (w, h) = g.dimensions();
    let at = |x: i64, y: i64| g.get_pixel(x.clamp(0, w as i64 - 1) as u32, y.clamp(0, h as i64 - 1) as u32)[0] as f32;
    GrayImage::from_fn(w, h, |x, y| {
        let (x, y) = (x as i64, y as i64);
        let gx = at(x + 1, y - 1) + 2.0 * at(x + 1, y) + at(x + 1, y + 1) - at(x - 1, y - 1) - 2.0 * at(x - 1, y) - at(x - 1, y + 1);
        let gy = at(x - 1, y + 1) + 2.0 * at(x, y + 1) + at(x + 1, y + 1) - at(x - 1, y - 1) - 2.0 * at(x, y - 1) - at(x + 1, y - 1);
        image::Luma([((gx * gx + gy * gy).sqrt() / 4.0).clamp(0.0, 255.0) as u8])
    })
}

fn soften(img: &RgbaImage, sigma: f32) -> Option<RgbaImage> {
    let bytes = gaussian8(img.as_raw(), img.dimensions(), Layout::Rgba, sigma).ok()?;
    RgbaImage::from_raw(img.width(), img.height(), bytes)
}

fn soften_gray(img: &RgbaImage, sigma: f32) -> Option<GrayImage> {
    let bytes = gaussian8(gray(img).as_raw(), img.dimensions(), Layout::Gray, sigma).ok()?;
    GrayImage::from_raw(img.width(), img.height(), bytes)
}

/// Blur filters straight colour and alpha independently. Other effects
/// preserve each input pixel's original opacity.
pub fn apply(effect: &str, img: &RgbaImage) -> Option<RgbaImage> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let scale = ((w as f32).powi(2) + (h as f32).powi(2)).sqrt() / 1000.0;
    let alpha = |x: u32, y: u32| img.get_pixel(x, y)[3];
    let out = match effect {
        "artisticBlur" => soften(img, (6.0 * scale).max(1.0))?,
        "artisticPencilGrayscale" | "artisticLineDrawing" | "artisticPhotocopy" => {
            let soft = soften_gray(img, (0.8 * scale).max(0.5))?;
            let e = edges(&soft);
            RgbaImage::from_fn(w, h, |x, y| {
                let ev = e.get_pixel(x, y)[0] as f32;
                let gv = soft.get_pixel(x, y)[0] as f32;
                let v = match effect {
                    "artisticPencilGrayscale" => 255.0 - ev * 2.0 - (255.0 - gv) * 0.25,
                    "artisticLineDrawing" => {
                        if ev > 28.0 {
                            255.0 - (ev - 28.0) * 3.0
                        } else {
                            255.0
                        }
                    }
                    _ => {
                        if ev > 40.0 || gv < 70.0 {
                            0.0
                        } else {
                            255.0
                        }
                    }
                };
                let v = v.clamp(0.0, 255.0) as u8;
                Rgba([v, v, v, alpha(x, y)])
            })
        }
        "artisticFilmGrain" => {
            // Deterministic noise, so the same picture gives the same grain.
            let mut seed: u32 = 0x9E37_79B9;
            RgbaImage::from_fn(w, h, |x, y| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let n = (seed % 61) as f32 - 30.0;
                let p = img.get_pixel(x, y);
                let c = |v: u8| ((v as f32 - 128.0) * 1.1 + 128.0 + n).clamp(0.0, 255.0) as u8;
                Rgba([c(p[0]), c(p[1]), c(p[2]), p[3]])
            })
        }
        "artisticCutout" => {
            // Reuse the filtered buffer for quantization instead of allocating
            // another full picture. Cutout keeps the source alpha.
            let mut soft = soften(img, (1.5 * scale).max(0.5))?;
            let q = |v: u8| ((v as f32 / 255.0 * 3.0).round() / 3.0 * 255.0) as u8;
            for (p, source) in soft.pixels_mut().zip(img.pixels()) {
                *p = Rgba([q(p[0]), q(p[1]), q(p[2]), source[3]]);
            }
            soft
        }
        "artisticGlowEdges" => {
            let e = edges(&gray(img));
            RgbaImage::from_fn(w, h, |x, y| {
                let k = (e.get_pixel(x, y)[0] as f32 / 255.0 * 2.5).min(1.0);
                let p = img.get_pixel(x, y);
                let c = |v: u8| (v as f32 * k + 255.0 * k * 0.3).clamp(0.0, 255.0) as u8;
                Rgba([c(p[0]), c(p[1]), c(p[2]), p[3]])
            })
        }
        _ => return None,
    };
    Some(out)
}

/// Decodes `data`, applies `effect` and encodes a PNG.
fn process(effect: &str, data: &[u8]) -> Result<Vec<u8>> {
    let img =
        super::compress::editing_image(data, u64::MAX).ok_or_else(|| bad("picture.artisticEffect", "this picture's format can't be processed"))?;
    let img = if img.width().max(img.height()) > MAX_SIDE { img.thumbnail(MAX_SIDE, MAX_SIDE) } else { img };
    let out = apply(effect, &img.into_rgba8()).ok_or_else(|| bad("picture.artisticEffect", "unknown effect"))?;
    nodalia_raster::encode::rgba8(out.width(), out.height(), out.as_raw(), nodalia_raster::encode::Color::Untagged)
        .map_err(|_| bad("picture.artisticEffect", "the processed picture couldn't be stored"))
}

fn artistic_effect(s: &mut Session, p: &Value) -> Result<Value> {
    let effect = match str_param(p, "effect") {
        Some("none") => None,
        Some(e) if EFFECTS.iter().any(|(n, _)| *n == e) => Some(e.to_string()),
        _ => return Err(bad("picture.artisticEffect", "`effect` is none or one of artisticBlur, artisticPencilGrayscale, …")),
    };
    let ids = targets(s, p)?;
    let st = s.doc()?;
    // Borrow original media until the edit starts. Only the new PNGs need to be retained.
    let mut results = Vec::new();
    for id in ids {
        let Some(ShapeKind::Picture { fill }) = st.shape(id).map(|sh| &sh.kind) else { continue };
        let original = fill.artistic.as_ref().map_or(fill.media, |a| a.original);
        let processed = if let Some(e) = &effect {
            let item = st.doc.media(original).ok_or_else(|| bad("picture.artisticEffect", "the picture's data is missing"))?;
            let stem = item.name.rsplit_once('.').map_or(item.name.as_str(), |(name, _)| name);
            Some((format!("{stem}-{e}.png"), process(e, &item.data)?))
        } else {
            None
        };
        results.push((id, original, processed));
    }
    if results.is_empty() {
        return Err(bad("picture.artisticEffect", "select a picture"));
    }
    let effect2 = effect.clone();
    s.edit(move |doc, sel| {
        let mut set = Vec::with_capacity(results.len());
        for (id, original, processed) in results {
            let m = match processed {
                Some((name, png)) => Some(doc.add_media(&name, "image/png", png).ok_or_else(|| bad("picture.artisticEffect", NO_ID_SPACE))?),
                None => None,
            };
            set.push((id, original, m));
        }
        let list = crate::shapes_mut(doc, sel).ok_or_else(|| bad("picture.artisticEffect", "no slide"))?;
        for (id, original, m) in set {
            if let Some(sh) = lamina_model::find_shape_mut(list, id)
                && let ShapeKind::Picture { fill } = &mut sh.kind
            {
                match (m, &effect2) {
                    (Some(m), Some(e)) => {
                        fill.media = m;
                        fill.svg = None;
                        fill.artistic = Some(Artistic { effect: e.clone(), original });
                    }
                    _ => {
                        fill.media = original;
                        fill.artistic = None;
                    }
                }
            }
        }
        Ok(())
    })?;
    Ok(json!({"effect": effect}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processed_png_preserves_effect_pixels_and_alpha() {
        let src = RgbaImage::from_fn(11, 3, |x, y| Rgba([(23 * x) as u8, 84, 150, (127 * y) as u8]));
        let mut input = std::io::Cursor::new(Vec::new());
        src.write_to(&mut input, image::ImageFormat::Png).unwrap();
        for &(effect, _) in EFFECTS {
            let png = process(effect, input.get_ref()).unwrap();
            assert_eq!(image::load_from_memory(&png).unwrap().to_rgba8(), apply(effect, &src).unwrap(), "{effect}");
        }
        assert!(process("unknown", input.get_ref()).is_err());
    }

    #[test]
    fn raster_blur_matches_the_previous_filter_on_gray_and_rgba() {
        for (w, h) in [(1, 25), (37, 1), (9, 13), (78, 123), (311, 43)] {
            let src = RgbaImage::from_fn(w, h, |x, y| Rgba([(x * 19) as u8, (y * 53) as u8, ((x + y) * 11) as u8, ((x ^ y) * 23) as u8]));
            for sigma in [0.5, 0.8, 1.0, 1.5, 4.25, 9.0, 25.46] {
                assert!(soften(&src, sigma).unwrap() == image::imageops::blur(&src, sigma), "RGBA {w}x{h} sigma {sigma}");
                assert!(soften_gray(&src, sigma).unwrap() == image::imageops::blur(&gray(&src), sigma), "gray {w}x{h} sigma {sigma}");
            }
        }
    }

    #[test]
    fn blur_filters_alpha_while_cutout_and_ink_preserve_it() {
        let src = RgbaImage::from_fn(29, 21, |x, y| Rgba([(x * 27) as u8, (y * 43) as u8, 115, if x < 12 { 0 } else { 255 }]));
        let blurred = apply("artisticBlur", &src).unwrap();
        assert_eq!(blurred, image::imageops::blur(&src, 1.0));
        assert!(blurred.get_pixel(11, 0)[3] > 0);
        let cutout = apply("artisticCutout", &src).unwrap();
        let reference = image::imageops::blur(&src, 0.5);
        for ((p, base), soft) in cutout.pixels().zip(src.pixels()).zip(reference.pixels()) {
            for i in 0..3 {
                assert_eq!(p[i], ((u16::from(soft[i]) + 42) / 85 * 85) as u8);
            }
            assert_eq!(p[3], base[3]);
        }
        for effect in ["artisticPencilGrayscale", "artisticLineDrawing", "artisticPhotocopy"] {
            let result = apply(effect, &src).unwrap();
            assert!(result.pixels().zip(src.pixels()).all(|(p, base)| p[3] == base[3]));
        }
        assert!(apply("artisticBlur", &RgbaImage::new(0, 2)).is_none());
    }
}
