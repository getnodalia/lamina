//! Picture Format ▸ Adjust ▸ Compress Pictures: downsample pictures to a target resolution for
//! the size they are shown at, and optionally delete their cropped-away areas.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use lamina_model::style::PictureFill;
use lamina_model::{MediaId, Shape, ShapeId, ShapeKind};
use serde_json::{Value, json};

use super::{CommandSpec, NO_ID_SPACE, bad, bool_or, cmd, f64_param, has_doc, targets};
use crate::{Result, Session};

pub fn specs() -> Vec<CommandSpec> {
    vec![cmd!(
        "picture.compress",
        "Compress Pictures",
        ["Picture Format", "Adjust"],
        None,
        "{ppi?: 330|220|150|96 (default 220), deleteCropped?: bool (default true), all?: bool (every picture in the presentation; default the selected pictures), ids?} → {pictures, before, after}",
        has_doc,
        compress
    )]
}

/// A picture compressed for one shape: new bytes, content type and the crop it now needs.
struct Packed {
    bytes: Vec<u8>,
    content_type: &'static str,
    crop: [f64; 4],
}

/// Whether `crop` cuts something away (and only cuts: negative values pad, and are kept).
fn real_crop(c: &[f64; 4]) -> bool {
    c.iter().all(|v| (0.0..1.0).contains(v)) && c.iter().any(|v| *v > 0.0) && c[0] + c[2] < 1.0 && c[1] + c[3] < 1.0
}

/// Largest picture decoded for compression, in pixels (a 61 MP camera frame fits); bigger ones
/// are left as they are.
const MAX_PIXELS: u64 = 64_000_000;
/// Most memory the decoder may allocate for one picture.
const MAX_DECODE_BYTES: u64 = 512 << 20;

/// Decode `data` within [`MAX_PIXELS`] and [`MAX_DECODE_BYTES`]: the size is read from the header
/// first, so a picture claiming to be huge is never decoded.
fn decode(data: &[u8], format: image::ImageFormat) -> Option<image::DynamicImage> {
    decode_with_limit(data, format, MAX_PIXELS)
}

/// Keep the artistic effect's size limit even for compatibility formats.
pub(super) fn effect_image(data: &[u8], max_side: u32) -> Option<image::DynamicImage> {
    let format = image::guess_format(data).ok()?;
    if format == image::ImageFormat::Png {
        match reduced_png(data, max_side) {
            Ok(Some(img)) => return Some(img),
            Ok(None) | Err(nodalia_raster::png::decode::Error::Unsupported) => {}
            Err(_) => return None,
        }
    }
    let img = if matches!(format, image::ImageFormat::Png | image::ImageFormat::Bmp) {
        decode_with_limit(data, format, u64::MAX)?
    } else {
        image::load_from_memory(data).ok()?
    };
    Some(if img.width().max(img.height()) > max_side { img.thumbnail(max_side, max_side) } else { img })
}

/// Average straight native samples before converting to the effect's RGBA8 surface.
/// Retain the full decoder for Adam7 and coordinates outside Raster's reduction range.
fn reduced_png(data: &[u8], max_side: u32) -> std::result::Result<Option<image::DynamicImage>, nodalia_raster::png::decode::Error> {
    use nodalia_raster::{
        png::decode::{Rows, header},
        reduce,
    };
    let info = header(data)?;
    let longest = info.width.max(info.height);
    if info.interlaced || longest <= max_side || longest > 1 << 22 {
        return Ok(None);
    }
    let scale = f64::from(max_side) / f64::from(longest);
    let scaled = |n: u32| ((f64::from(n) * scale).round() as u32).max(1);
    let size = (scaled(info.width), scaled(info.height));
    let rows = Rows::progressive(data, u64::MAX, MAX_DECODE_BYTES)?;
    let layout = rows.layout();
    let samples = if rows.is_16_bit() { Samples::Deep(reduce::thumbnail16(rows, size)?) } else { Samples::Byte(reduce::thumbnail8(rows, size)?) };
    png_image(size, layout, samples).map(Some)
}

fn decode_with_limit(data: &[u8], format: image::ImageFormat, max_pixels: u64) -> Option<image::DynamicImage> {
    if format == image::ImageFormat::Bmp {
        use nodalia_raster::{
            decode::{Decoder, Error},
            encode::Layout,
        };
        match Decoder::bmp(data) {
            Ok(reader) => {
                let (w, h) = reader.dimensions();
                if u64::from(w) * u64::from(h) > max_pixels {
                    return None;
                }
                // Adopt the decoded samples directly. Do not lose colour under transparent
                // pixels, or allocate an alpha plane for an opaque image.
                let pixels = reader.samples8(MAX_DECODE_BYTES).ok()?;
                return match reader.layout() {
                    Layout::Rgb => image::RgbImage::from_raw(w, h, pixels).map(image::DynamicImage::ImageRgb8),
                    Layout::Rgba => image::RgbaImage::from_raw(w, h, pixels).map(image::DynamicImage::ImageRgba8),
                    _ => None,
                };
            }
            Err(Error::Unsupported) => {}
            Err(_) => return None,
        }
    }
    if format == image::ImageFormat::Png {
        use nodalia_raster::png::decode::{Decoder, Error};
        match Decoder::new(data, max_pixels, MAX_DECODE_BYTES) {
            Ok(reader) => {
                let samples = if reader.is_16_bit() { Samples::Deep(reader.samples16().ok()?) } else { Samples::Byte(reader.samples8().ok()?) };
                return png_image(reader.dimensions(), reader.layout(), samples).ok();
            }
            Err(Error::Unsupported) => {}
            Err(_) => return None,
        }
    }
    let (w, h) = image::ImageReader::with_format(std::io::Cursor::new(data), format).into_dimensions().ok()?;
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > max_pixels {
        return None;
    }
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(data), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(w);
    limits.max_image_height = Some(h);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    reader.limits(limits);
    reader.decode().ok()
}

enum Samples {
    Byte(Vec<u8>),
    Deep(Vec<u16>),
}

// Full and reduced PNGs transfer their final samples without copying.
fn png_image(
    (w, h): (u32, u32),
    layout: nodalia_raster::encode::Layout,
    samples: Samples,
) -> std::result::Result<image::DynamicImage, nodalia_raster::png::decode::Error> {
    use image::{DynamicImage as D, ImageBuffer};
    use nodalia_raster::{encode::Layout, png::decode::Error};
    match (samples, layout) {
        (Samples::Byte(v), Layout::Gray) => ImageBuffer::from_raw(w, h, v).map(D::ImageLuma8),
        (Samples::Byte(v), Layout::GrayAlpha) => ImageBuffer::from_raw(w, h, v).map(D::ImageLumaA8),
        (Samples::Byte(v), Layout::Rgb) => ImageBuffer::from_raw(w, h, v).map(D::ImageRgb8),
        (Samples::Byte(v), Layout::Rgba) => ImageBuffer::from_raw(w, h, v).map(D::ImageRgba8),
        (Samples::Deep(v), Layout::Gray) => ImageBuffer::from_raw(w, h, v).map(D::ImageLuma16),
        (Samples::Deep(v), Layout::GrayAlpha) => ImageBuffer::from_raw(w, h, v).map(D::ImageLumaA16),
        (Samples::Deep(v), Layout::Rgb) => ImageBuffer::from_raw(w, h, v).map(D::ImageRgb16),
        (Samples::Deep(v), Layout::Rgba) => ImageBuffer::from_raw(w, h, v).map(D::ImageRgba16),
    }
    .ok_or(Error::Invalid)
}

/// Preserve the source channel count and sample precision after resizing.
/// Float images retain the existing conversion policy.
fn picture_png(img: &image::DynamicImage) -> Option<Vec<u8>> {
    use image::DynamicImage as I;
    use nodalia_raster::encode::{Color, Layout, samples8, samples16};
    let (w, h) = (img.width(), img.height());
    let color = Color::Untagged;
    match img {
        I::ImageLuma8(p) => samples8(w, h, Layout::Gray, p.as_raw(), color),
        I::ImageLumaA8(p) => samples8(w, h, Layout::GrayAlpha, p.as_raw(), color),
        I::ImageRgb8(p) => samples8(w, h, Layout::Rgb, p.as_raw(), color),
        I::ImageRgba8(p) => samples8(w, h, Layout::Rgba, p.as_raw(), color),
        I::ImageLuma16(p) => samples16(w, h, Layout::Gray, p.as_raw(), color),
        I::ImageLumaA16(p) => samples16(w, h, Layout::GrayAlpha, p.as_raw(), color),
        I::ImageRgb16(p) => samples16(w, h, Layout::Rgb, p.as_raw(), color),
        I::ImageRgba16(p) => samples16(w, h, Layout::Rgba, p.as_raw(), color),
        _ => {
            let mut out = std::io::Cursor::new(Vec::new());
            img.write_to(&mut out, image::ImageFormat::Png).ok()?;
            return Some(out.into_inner());
        }
    }
    .ok()
}

/// Compress `data` for a picture shown `w_pt` × `h_pt` with `crop`, at `ppi`. `None` when the
/// format isn't a raster we re-encode (SVG, EMF, GIF…) or nothing would get smaller.
fn pack(data: &[u8], crop: [f64; 4], w_pt: f64, h_pt: f64, ppi: f64, delete_cropped: bool) -> Option<Packed> {
    use image::ImageFormat as F;
    let format = image::guess_format(data).ok()?;
    if !matches!(format, F::Png | F::Jpeg | F::Bmp | F::Tiff | F::WebP) {
        return None;
    }
    let mut img = decode(data, format)?;
    let (iw, ih) = (img.width() as f64, img.height() as f64);
    if iw < 1.0 || ih < 1.0 {
        return None;
    }
    let cut = delete_cropped && real_crop(&crop);
    let mut new_crop = crop;
    // The share of the image that is visible across and down.
    let (mut fx, mut fy) = ((1.0 - crop[0] - crop[2]).max(0.01), (1.0 - crop[1] - crop[3]).max(0.01));
    if cut {
        let x = (crop[0] * iw).floor() as u32;
        let y = (crop[1] * ih).floor() as u32;
        let w = ((fx * iw).round() as u32).clamp(1, img.width() - x.min(img.width() - 1));
        let h = ((fy * ih).round() as u32).clamp(1, img.height() - y.min(img.height() - 1));
        img = img.crop_imm(x, y, w, h);
        new_crop = [0.0; 4];
        (fx, fy) = (1.0, 1.0);
    } else if !crop.iter().all(|v| v.is_finite()) {
        return None;
    }
    // Pixels needed for the whole (possibly still cropped) image at `ppi`.
    let need_w = (w_pt.abs() / 72.0 * ppi / fx).ceil().max(1.0);
    let need_h = (h_pt.abs() / 72.0 * ppi / fy).ceil().max(1.0);
    let k = (need_w / img.width() as f64).max(need_h / img.height() as f64);
    let resized = k < 1.0;
    if resized {
        let w = ((img.width() as f64 * k).round() as u32).max(1);
        let h = ((img.height() as f64 * k).round() as u32).max(1);
        img = img.resize_exact(w, h, image::imageops::FilterType::Lanczos3);
    }
    if !resized && !cut {
        return None;
    }
    // Only the JPEG path flattens to RGB. PNG needs no alpha scan or RGBA copy.
    let (bytes, content_type) = if format == F::Jpeg && !img.color().has_alpha() {
        let rgb = img.into_rgb8();
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85).encode_image(&rgb).ok()?;
        (out, "image/jpeg")
    } else {
        (picture_png(&img)?, "image/png")
    };
    // Never make a picture bigger just to resample it; deleting a crop is worth it regardless.
    if bytes.len() >= data.len() && !cut {
        return None;
    }
    Some(Packed { bytes, content_type, crop: new_crop })
}

/// Pictures accepted by `want`, with width and height measured in slide space through group transforms.
fn pictures_mut<'a>(
    shapes: &'a mut [Shape],
    want: &dyn Fn(ShapeId) -> bool,
    out: &mut Vec<(&'a mut Shape, f64, f64)>,
    to_slide: lamina_geom::Affine,
    depth: usize,
) {
    if depth > 64 {
        return;
    }
    for sh in shapes {
        let Some(xfrm) = sh.xfrm else { continue };
        let local_to_slide = to_slide * xfrm.affine();
        if matches!(&sh.kind, ShapeKind::Picture { .. }) && want(sh.id) {
            let origin = local_to_slide * lamina_geom::Point::ZERO;
            let across = local_to_slide * lamina_geom::Point::new(xfrm.w, 0.0);
            let down = local_to_slide * lamina_geom::Point::new(0.0, xfrm.h);
            out.push((sh, (across - origin).hypot(), (down - origin).hypot()));
            continue;
        }
        if let ShapeKind::Group { children, child } = &mut sh.kind {
            let child_rect = lamina_geom::Rect::new(child.x, child.y, child.x + child.w, child.y + child.h);
            let child_to_slide = to_slide * lamina_geom::group_child_affine(&xfrm, child_rect);
            pictures_mut(children, want, out, child_to_slide, depth + 1);
        }
    }
}

fn compress(s: &mut Session, p: &Value) -> Result<Value> {
    let ppi = f64_param(p, "ppi").unwrap_or(220.0);
    if !ppi.is_finite() || !(36.0..=1200.0).contains(&ppi) {
        return Err(bad("picture.compress", "`ppi` must be between 36 and 1200 (PowerPoint offers 330, 220, 150 and 96)"));
    }
    let delete_cropped = bool_or(p, "deleteCropped", true);
    let all = bool_or(p, "all", false);
    let ids: HashSet<ShapeId> = if all { HashSet::new() } else { targets(s, p)?.into_iter().collect() };
    if !all && ids.is_empty() {
        return Err(bad("picture.compress", "select a picture, or pass all: true"));
    }
    let current = s.doc()?.selection.slide;
    s.edit(|doc, _| {
        let want = |id: ShapeId| all || ids.contains(&id);
        let mut before = 0usize;
        let mut after = 0usize;
        let mut count = 0usize;
        let mut changed: Vec<MediaId> = vec![];
        // The same picture at the same size and crop compresses once.
        let mut cache: HashMap<(u32, [u64; 4], u64, u64), Option<(MediaId, [f64; 4], usize)>> = HashMap::new();
        let range: Vec<usize> = if all { (0..doc.slides.len()).collect() } else { vec![current] };
        for i in range {
            let Some(slide) = doc.slides.get(i).cloned() else { continue };
            let mut slide = slide.as_ref().clone();
            let mut pics = vec![];
            pictures_mut(&mut slide.shapes, &want, &mut pics, lamina_geom::Affine::IDENTITY, 0);
            let mut touched = false;
            for (sh, w, h) in pics {
                let ShapeKind::Picture { fill } = &mut sh.kind else { continue };
                // A picture drawn from its SVG has nothing to compress: the vector is already small.
                if fill.svg.is_some() {
                    continue;
                }
                let PictureFill { media, crop, .. } = fill.clone();
                let key = (media.0, crop.map(f64::to_bits), w.to_bits(), h.to_bits());
                let hit = match cache.get(&key) {
                    Some(v) => *v,
                    None => {
                        let packed = doc.media(media).filter(|m| !m.data.is_empty()).and_then(|m| {
                            let old = m.data.len();
                            pack(&m.data, crop, w, h, ppi, delete_cropped).map(|pk| (pk, old, m.name.clone()))
                        });
                        let v = match packed {
                            Some((pk, old, name)) => {
                                before += old;
                                after += pk.bytes.len();
                                let stem = std::path::Path::new(&name).file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or(name);
                                let ext = if pk.content_type == "image/jpeg" { "jpg" } else { "png" };
                                let id = doc
                                    .add_media(&format!("{stem}.{ext}"), pk.content_type, pk.bytes)
                                    .ok_or_else(|| bad("picture.compress", NO_ID_SPACE))?;
                                Some((id, pk.crop, old))
                            }
                            None => None,
                        };
                        cache.insert(key, v);
                        v
                    }
                };
                if let Some((id, new_crop, _)) = hit {
                    changed.push(media);
                    fill.media = id;
                    fill.crop = new_crop;
                    count += 1;
                    touched = true;
                }
            }
            if touched && let Some(sl) = doc.slides.get_mut(i) {
                *sl = Arc::new(slide);
            }
        }
        // Drop the originals nothing uses any more, so the saved file actually shrinks.
        if !changed.is_empty() {
            // Typed walk of every reference (artistic originals, fills, posters, sounds, fonts…).
            let used: HashSet<MediaId> = crate::media_refs::presentation_media(doc).into_iter().collect();
            doc.media.retain(|m| !changed.contains(&m.id) || used.contains(&m.id));
        }
        Ok(json!({"pictures": count, "before": before, "after": after, "ppi": ppi}))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bmp_edits_preserve_native_channels_and_enforce_pixel_limits() {
        use nodalia_raster::{bmp, encode::Layout};
        let mut b = bmp::indexed(3, 1, &[1, 0, 1], &[[10, 20, 30], [40, 50, 60]]).expect("fixture");
        b[28] = 4;
        b[30] = 2;
        b[62..].copy_from_slice(&[3, 0x10, 0, 1]);
        let img = decode_with_limit(&b, image::ImageFormat::Bmp, 3).expect("native indexed BMP");
        assert_eq!(img.as_bytes(), &[40, 50, 60, 10, 20, 30, 40, 50, 60]);
        assert_eq!(effect_image(&b, 2).unwrap(), img.thumbnail(2, 2));
        assert!(decode_with_limit(&b, image::ImageFormat::Bmp, 2).is_none());
        assert!(effect_image(&b[..b.len() - 1], 3).is_none());
        let pixels = [13, 5, 177, 0, 211, 1, 60, 127];
        let rgba = bmp::samples8(2, 1, Layout::Rgba, &pixels).expect("masked BMP");
        assert_eq!(decode(&rgba, image::ImageFormat::Bmp).expect("RGBA").as_bytes(), pixels);
        assert!(decode_with_limit(&rgba, image::ImageFormat::Bmp, 1).is_none());
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 7 % 256) as u8, (y * 5 % 256) as u8, ((x ^ y) % 256) as u8]));
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn png_recompression_preserves_channels_depth_and_transparent_samples() {
        use image::{DynamicImage as I, ImageBuffer, Luma, LumaA, Rgb, Rgba};
        let samples = [
            I::ImageLuma8(ImageBuffer::from_pixel(5, 3, Luma([137]))),
            I::ImageLumaA8(ImageBuffer::from_pixel(5, 3, LumaA([44, 0]))),
            I::ImageRgb8(ImageBuffer::from_pixel(5, 3, Rgb([33, 99, 199]))),
            I::ImageRgba8(ImageBuffer::from_pixel(5, 3, Rgba([22, 111, 66, 0]))),
            I::ImageLuma16(ImageBuffer::from_pixel(5, 3, Luma([4242]))),
            I::ImageLumaA16(ImageBuffer::from_pixel(5, 3, LumaA([2033, 123]))),
            I::ImageRgb16(ImageBuffer::from_pixel(5, 3, Rgb([1, 2000, 65534]))),
            I::ImageRgba16(ImageBuffer::from_fn(5, 3, |x, y| Rgba([x as u16, y as u16, 0xabcd, (x * y * 6000) as u16]))),
        ];
        for img in samples {
            let encoded = picture_png(&img).unwrap();
            let native = decode(&encoded, image::ImageFormat::Png).unwrap();
            assert_eq!(native.color(), img.color());
            assert_eq!(native.as_bytes(), img.as_bytes());
            let decoded = image::load_from_memory(&encoded).unwrap();
            assert_eq!(decoded.color(), img.color());
            assert_eq!(decoded.as_bytes(), img.as_bytes());
        }
    }

    #[test]
    fn artistic_png_reduction_preserves_native_samples() {
        use nodalia_raster::encode::{Color, Layout, samples8, samples16};
        for (layout, channels) in [(Layout::Gray, 1), (Layout::GrayAlpha, 2), (Layout::Rgb, 3), (Layout::Rgba, 4)] {
            for (w, h) in [(12, 8), (7, 11), (1, 21), (15, 1)] {
                let deep = (0..w * h * channels).map(|i| (i * 9117) as u16).collect::<Vec<_>>();
                let bytes = deep.iter().map(|&v| v as u8).collect::<Vec<_>>();
                for file in [samples8(w, h, layout, &bytes, Color::Untagged), samples16(w, h, layout, &deep, Color::Untagged)] {
                    let data = file.unwrap();
                    let reference = image::load_from_memory(&data).unwrap();
                    let reduced = reduced_png(&data, 6).unwrap().unwrap();
                    let expected = reference.thumbnail(6, 6);
                    assert_eq!(reduced.color(), reference.color());
                    assert_eq!(reduced, expected);
                    assert!(reduced_png(&data, w.max(h)).unwrap().is_none());
                    assert_eq!(effect_image(&data, w.max(h)).unwrap(), reference);
                }
            }
        }
    }

    #[test]
    fn artistic_png_uses_exact_boundaries_and_checks_the_tail() {
        use nodalia_raster::{
            encode::{Color, Layout, samples8},
            png::decode::Error,
        };
        // 125 is the boundary between cells 23 and 24. A floating-point
        // right edge can otherwise count its brightness in both cells.
        let mut line = [0; 250];
        line[125] = 252;
        let mut data = samples8(250, 1, Layout::Gray, &line, Color::Untagged).unwrap();
        let img = effect_image(&data, 48).unwrap();
        assert_eq!((img.width(), img.height()), (48, 1));
        assert_eq!(&img.as_bytes()[23..25], &[0, 42]);
        let last_crc_byte = data.len() - 13;
        data[last_crc_byte] ^= 1;
        assert!(effect_image(&data, 48).is_none());
        assert_eq!(reduced_png(&png_header(16_384, 16_384), 48), Err(Error::Limit));
    }

    #[test]
    fn pack_downsamples_to_the_shown_size() {
        // 2000 px shown at 1 inch: 150 ppi needs 150 px.
        let pk = pack(&png(2000, 1000), [0.0; 4], 72.0, 36.0, 150.0, true).unwrap();
        let img = image::load_from_memory(&pk.bytes).unwrap();
        assert_eq!((img.width(), img.height()), (150, 75));
        assert_eq!(pk.content_type, "image/png");
        // Already small enough: nothing to do.
        assert!(pack(&png(100, 50), [0.0; 4], 72.0, 36.0, 150.0, true).is_none());
        // Not a raster we re-encode.
        assert!(pack(b"<svg xmlns='http://www.w3.org/2000/svg'/>", [0.0; 4], 72.0, 72.0, 150.0, true).is_none());
    }

    #[test]
    fn grouped_pictures_use_their_displayed_size() {
        let mut s = Session::with_new();
        let original = png(600, 600);
        s.edit(|doc, _| {
            let media = doc.add_media("grouped.png", "image/png", original.clone()).ok_or_else(|| bad("test", "media"))?;
            let picture = Shape {
                id: ShapeId(70_101),
                xfrm: Some(lamina_geom::Xfrm::new(0.0, 0.0, 72.0, 72.0)),
                kind: ShapeKind::Picture { fill: PictureFill { media, ..Default::default() } },
                ..Default::default()
            };
            let nested = Shape {
                id: ShapeId(70_102),
                xfrm: Some(lamina_geom::Xfrm::new(0.0, 0.0, 72.0, 72.0)),
                kind: ShapeKind::Group { children: vec![picture], child: lamina_geom::Xfrm::new(0.0, 0.0, 72.0, 72.0) },
                ..Default::default()
            };
            let group = Shape {
                id: ShapeId(70_103),
                xfrm: Some(lamina_geom::Xfrm::new(0.0, 0.0, 720.0, 720.0)),
                kind: ShapeKind::Group { children: vec![nested], child: lamina_geom::Xfrm::new(0.0, 0.0, 72.0, 72.0) },
                ..Default::default()
            };
            let slide = doc.slides.first_mut().ok_or_else(|| bad("test", "slide"))?;
            Arc::make_mut(slide).shapes.push(group);
            Ok(())
        })
        .unwrap();

        let result = s.execute("picture.compress", &json!({"all": true, "ppi": 96, "deleteCropped": false})).unwrap();
        assert_eq!(result["pictures"], 0, "a 600 px image displayed at 720×720 pt is already below the requested sampling density");
        assert!(
            s.doc().unwrap().doc.media.iter().any(|m| m.data.as_slice() == original.as_slice()),
            "the under-target original media must remain untouched"
        );
    }

    #[test]
    fn anisotropic_nested_group_scaling_controls_sampling_dimensions() {
        let mut s = Session::with_new();
        let original = png(2000, 1000);
        s.edit(|doc, _| {
            let media = doc.add_media("scaled-group.png", "image/png", original).ok_or_else(|| bad("test", "media"))?;
            let picture = Shape {
                id: ShapeId(70_111),
                xfrm: Some(lamina_geom::Xfrm::new(0.0, 0.0, 72.0, 72.0)),
                kind: ShapeKind::Picture { fill: PictureFill { media, ..Default::default() } },
                ..Default::default()
            };
            let nested = Shape {
                id: ShapeId(70_112),
                xfrm: Some(lamina_geom::Xfrm::new(0.0, 0.0, 72.0, 72.0)),
                kind: ShapeKind::Group { children: vec![picture], child: lamina_geom::Xfrm::new(0.0, 0.0, 72.0, 72.0) },
                ..Default::default()
            };
            let group = Shape {
                id: ShapeId(70_113),
                xfrm: Some(lamina_geom::Xfrm::new(0.0, 0.0, 720.0, 360.0)),
                kind: ShapeKind::Group { children: vec![nested], child: lamina_geom::Xfrm::new(0.0, 0.0, 72.0, 72.0) },
                ..Default::default()
            };
            let slide = doc.slides.first_mut().ok_or_else(|| bad("test", "slide"))?;
            Arc::make_mut(slide).shapes.push(group);
            Ok(())
        })
        .unwrap();

        let result = s.execute("picture.compress", &json!({"all": true, "ppi": 96, "deleteCropped": false})).unwrap();
        assert_eq!(result["pictures"], 1);
        let slide = s.doc().unwrap().doc.slides.first().unwrap();
        let picture = slide.shapes.iter().find(|sh| sh.id == ShapeId(70_113)).unwrap();
        let ShapeKind::Group { children, .. } = &picture.kind else { panic!("outer group expected") };
        let ShapeKind::Group { children, .. } = &children[0].kind else { panic!("nested group expected") };
        let ShapeKind::Picture { fill } = &children[0].kind else { panic!("picture expected") };
        let media = s.doc().unwrap().doc.media(fill.media).unwrap();
        let image = image::load_from_memory(&media.data).unwrap();
        assert_eq!((image.width(), image.height()), (960, 480));
    }

    #[test]
    fn ungrouped_picture_still_compresses_and_deletes_its_crop() {
        let mut s = Session::with_new();
        let original = png(800, 800);
        s.edit(|doc, _| {
            let media = doc.add_media("cropped.png", "image/png", original).ok_or_else(|| bad("test", "media"))?;
            let slide = doc.slides.first_mut().ok_or_else(|| bad("test", "slide"))?;
            Arc::make_mut(slide).shapes.push(Shape {
                id: ShapeId(70_104),
                xfrm: Some(lamina_geom::Xfrm::new(0.0, 0.0, 72.0, 72.0)),
                kind: ShapeKind::Picture { fill: PictureFill { media, crop: [0.5, 0.0, 0.0, 0.0], ..Default::default() } },
                ..Default::default()
            });
            Ok(())
        })
        .unwrap();

        let result = s.execute("picture.compress", &json!({"all": true, "ppi": 96, "deleteCropped": true})).unwrap();
        assert_eq!(result["pictures"], 1);
        let slide = s.doc().unwrap().doc.slides.first().unwrap();
        let picture = slide.shapes.iter().find(|sh| sh.id == ShapeId(70_104)).unwrap();
        let ShapeKind::Picture { fill } = &picture.kind else { panic!("picture expected") };
        assert_eq!(fill.crop, [0.0; 4]);
        let media = s.doc().unwrap().doc.media(fill.media).unwrap();
        let image = image::load_from_memory(&media.data).unwrap();
        assert_eq!((image.width(), image.height()), (96, 192));
    }

    #[test]
    fn pack_deletes_cropped_areas_or_keeps_them() {
        let src = png(400, 400);
        // Left half cropped away, shown 2 in wide at 100 ppi → 200 px of the visible half.
        let pk = pack(&src, [0.5, 0.0, 0.0, 0.0], 144.0, 288.0, 100.0, true).unwrap();
        assert_eq!(pk.crop, [0.0; 4]);
        let img = image::load_from_memory(&pk.bytes).unwrap();
        assert_eq!((img.width(), img.height()), (200, 400));
        // Keeping the crop: the whole image stays, scaled so the visible half has its pixels.
        let pk = pack(&src, [0.5, 0.0, 0.0, 0.0], 72.0, 72.0, 100.0, false).unwrap();
        assert_eq!(pk.crop, [0.5, 0.0, 0.0, 0.0]);
        let img = image::load_from_memory(&pk.bytes).unwrap();
        assert_eq!(img.width(), 200);
    }

    /// A PNG whose header claims `w` × `h` (no pixel data): enough for the size check.
    fn png_header(w: u32, h: u32) -> Vec<u8> {
        fn crc(bytes: &[u8]) -> u32 {
            let mut c = 0xFFFF_FFFFu32;
            for b in bytes {
                c ^= u32::from(*b);
                for _ in 0..8 {
                    c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                }
            }
            !c
        }
        fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
            let body: Vec<u8> = kind.iter().chain(data).copied().collect();
            out.extend((data.len() as u32).to_be_bytes());
            out.extend(&body);
            out.extend(crc(&body).to_be_bytes());
        }
        let mut ihdr = w.to_be_bytes().to_vec();
        ihdr.extend(h.to_be_bytes());
        ihdr.extend([8, 2, 0, 0, 0]);
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        chunk(&mut out, b"IHDR", &ihdr);
        // A nonempty IDAT reaches the decoded-size guard before inflation.
        chunk(&mut out, b"IDAT", &[0x78, 0x9c]);
        chunk(&mut out, b"IEND", &[]);
        out
    }

    #[test]
    fn huge_pictures_are_not_decoded() {
        // 72 MP: over the cap, though within what the decoder would allocate by default.
        let data = png_header(9_000, 8_000);
        assert_eq!(
            image::ImageReader::with_format(std::io::Cursor::new(&data), image::ImageFormat::Png).into_dimensions().ok(),
            Some((9_000, 8_000))
        );
        assert!(decode(&data, image::ImageFormat::Png).is_none());
        assert!(pack(&data, [0.0; 4], 72.0, 72.0, 96.0, true).is_none());
    }

    /// Compressing a picture whose media is also another picture's artistic-effect original must
    /// keep that media: the effect needs it to be changed or removed.
    #[test]
    fn media_still_used_as_an_artistic_original_is_kept() {
        use lamina_model::style::Artistic;
        let mut s = Session::with_new();
        let big = png(1200, 600);
        let processed = png(1100, 600);
        s.edit(|doc, _| {
            let original = doc.add_media("original.png", "image/png", big.clone()).expect("media");
            let shown = doc.add_media("processed.png", "image/png", processed.clone()).expect("media");
            let slide = Arc::make_mut(doc.slides.first_mut().ok_or_else(|| bad("test", "no slide"))?);
            let xfrm = Some(lamina_geom::Xfrm::new(0.0, 0.0, 72.0, 36.0));
            let with_effect =
                PictureFill { media: shown, artistic: Some(Artistic { effect: "artisticBlur".into(), original }), ..Default::default() };
            slide.shapes.push(Shape { id: ShapeId(70_001), xfrm, kind: ShapeKind::Picture { fill: with_effect }, ..Default::default() });
            slide.shapes.push(Shape {
                id: ShapeId(70_002),
                xfrm,
                kind: ShapeKind::Picture { fill: PictureFill { media: original, ..Default::default() } },
                ..Default::default()
            });
            Ok(())
        })
        .unwrap();
        let r = s.execute("picture.compress", &json!({"all": true, "ppi": 96})).unwrap();
        assert_eq!(r["pictures"], 2, "{r}");
        let doc = &s.doc().unwrap().doc;
        // Every reference left in the deck resolves to media that is still there.
        for id in crate::media_refs::presentation_media(doc) {
            assert!(doc.media(id).is_some(), "{id:?} was deleted while still referenced");
        }
        assert!(doc.media.iter().any(|m| m.data.as_slice() == big.as_slice()), "the artistic original was deleted");
        assert!(!doc.media.iter().any(|m| m.data.as_slice() == processed.as_slice()), "the replaced processed picture is dropped");
    }
}
