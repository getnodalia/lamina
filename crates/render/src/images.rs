//! Decoded pictures shared by every render on this process, keyed by the media bytes' address and
//! the requested size level and adjustments, so each picture is decoded once per size.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use lamina_model::style::PictureAdjust;
use nodalia_raster::gif;
use vello_cpu::Pixmap;

const BUDGET: usize = 512 << 20;

/// Largest straight-RGBA picture a decode may produce (bytes, 4 per pixel). Checked from the
/// header before decoding and again before the conversion to RGBA, which the decoder's own
/// allocation limit doesn't cover (a grey image converts to four times its decoded size).
const MAX_RGBA: u64 = 512 << 20;

/// Pictures that failed to decode, remembered so they aren't retried every frame: at most this
/// many, holding at most this many encoded bytes (oldest forgotten first). Larger failed inputs
/// aren't kept at all.
const BAD_MAX: usize = 256;
const BAD_BUDGET: usize = 64 << 20;

struct Entry {
    _bytes: Arc<Vec<u8>>,
    pm: Arc<Pixmap>,
    stamp: u64,
}

#[derive(Default)]
struct Cache {
    map: HashMap<(usize, u32, u64), Entry>,
    bytes: usize,
    clock: u64,
    /// Failed sources by address; each holds its bytes so the address can't be reused while it
    /// is listed. `bad_order` is oldest first; `bad_bytes` their encoded size.
    bad: HashMap<usize, Arc<Vec<u8>>>,
    bad_order: VecDeque<usize>,
    bad_bytes: usize,
    /// GIFs by bytes address and adjustments (`None`: not animated); the bytes stay alive with them.
    /// Decoded animations by (bytes, adjustments), each with the clock of its last use.
    anims: HashMap<(usize, u64), (Arc<Vec<u8>>, Option<Arc<Anim>>, u64)>,
}

/// Longest side, total decoded size and frame count kept for one animated GIF; the largest canvas
/// decoded at all; and the decoded size of all cached GIFs together. Hostile GIFs (millions of
/// tiny frames, a huge canvas) stop at these instead of exhausting memory.
const GIF_SIDE: u32 = 1024;
const GIF_BUDGET: usize = 64 << 20;
const GIF_MAX_FRAMES: usize = 1000;
const GIF_MAX_CANVAS: u64 = 4096 * 4096;
const GIF_MAX_TOTAL_CANVAS_PIXELS: u64 = 256 * 1024 * 1024;
const GIF_CACHE_BUDGET: usize = 192 << 20;

/// The frames of an animated GIF and when each one ends, in seconds from the start of a loop.
struct Anim {
    frames: Vec<Arc<Pixmap>>,
    ends: Vec<f64>,
}

impl Anim {
    /// Decoded bytes held by the frames.
    fn bytes(&self) -> usize {
        self.frames.iter().map(|f| f.width() as usize * f.height() as usize * 4).sum()
    }

    /// The frame showing `t` seconds into the (looping) animation and the seconds until the next.
    fn at(&self, t: f64) -> (usize, f64) {
        let total = self.ends.last().copied().unwrap_or(0.0);
        if total <= 0.0 || !t.is_finite() {
            return (0, 1.0);
        }
        let local = t.max(0.0) % total;
        let i = self.ends.partition_point(|e| *e <= local).min(self.ends.len().saturating_sub(1));
        (i, (self.ends.get(i).copied().unwrap_or(total) - local).max(0.001))
    }
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Cache) -> R) -> R {
    let mut g = CACHE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    f(g.get_or_insert_with(Cache::default))
}

fn adjust_key(a: &PictureAdjust) -> u64 {
    use std::hash::Hasher;
    // A real hash: an FNV-style xor-multiply mix let (b, c) and (-b, -c) collide (the sign bits
    // cancel), so a picture brightened and contrasted showed the darkened copy's pixels.
    let mut hs = std::hash::DefaultHasher::new();
    let mut mix = |v: u64| hs.write_u64(v);
    mix(a.brightness.to_bits());
    mix(a.contrast.to_bits());
    mix(a.saturation.unwrap_or(1.0).to_bits());
    mix(a.grayscale as u64);
    mix(a.bilevel.map_or(u64::MAX, f64::to_bits));
    mix(a.alpha_inv as u64);
    mix(a.sharpen.to_bits());
    if let Some(c) = a.clear_color {
        mix(((c.r as u64) << 16) | ((c.g as u64) << 8) | c.b as u64 | 1 << 40);
    }
    if let Some((d, l)) = duotone_rgb(a) {
        for c in [d, l] {
            mix(((c.r as u64) << 24) | ((c.g as u64) << 16) | ((c.b as u64) << 8) | c.a as u64 | 1 << 41);
        }
    }
    hs.finish()
}

/// The duotone's dark and light colours. The painter resolves them to plain RGB first (see
/// `paint::resolved`); a colour that is still a scheme reference falls back to black and white.
fn duotone_rgb(a: &PictureAdjust) -> Option<(lamina_color::Rgba, lamina_color::Rgba)> {
    use lamina_model::style::ColorBase;
    let (d, l) = a.duotone.as_ref()?;
    let rgb = |c: &lamina_model::style::ColorRef, or: lamina_color::Rgba| match &c.base {
        ColorBase::Rgb { rgb } if c.mods.is_empty() => *rgb,
        _ => or,
    };
    Some((rgb(d, lamina_color::Rgba::BLACK), rgb(l, lamina_color::Rgba::WHITE)))
}

/// Decode encoded bytes (PNG, JPEG, GIF, WebP, BMP, TIFF; SVG, WMF and EMF drawn at
/// [`crate::metafile::DEFAULT_SIDE`]) to straight RGBA.
pub fn decode(bytes: &[u8]) -> Option<image::RgbaImage> {
    decode_at(bytes, crate::metafile::DEFAULT_SIDE)
}

/// [`decode`], with a metafile drawn with its longer side `side` px.
fn decode_at(bytes: &[u8], side: u32) -> Option<image::RgbaImage> {
    if bytes.len() > 512 << 20 {
        return None;
    }
    if crate::metafile::is_metafile(bytes) {
        return crate::metafile::rasterize(bytes, side);
    }
    if let Some(svg) = crate::svgpic::svg_bytes(bytes) {
        return crate::svgpic::rasterize(&svg, side);
    }
    decode_raster(bytes, MAX_RGBA)
}

impl Cache {
    /// Remember that `bytes` doesn't decode, within [`BAD_MAX`] and [`BAD_BUDGET`].
    fn mark_bad(&mut self, addr: usize, bytes: &Arc<Vec<u8>>) {
        if bytes.len() > BAD_BUDGET || self.bad.contains_key(&addr) {
            return;
        }
        while self.bad.len() >= BAD_MAX || self.bad_bytes + bytes.len() > BAD_BUDGET {
            let Some(old) = self.bad_order.pop_front() else { break };
            if let Some(b) = self.bad.remove(&old) {
                self.bad_bytes = self.bad_bytes.saturating_sub(b.len());
            }
        }
        self.bad.insert(addr, bytes.clone());
        self.bad_order.push_back(addr);
        self.bad_bytes += bytes.len();
    }

    fn is_bad(&self, addr: usize, bytes: &Arc<Vec<u8>>) -> bool {
        self.bad.get(&addr).is_some_and(|b| Arc::ptr_eq(b, bytes))
    }
}

/// Whether a `w` × `h` picture fits [`MAX_RGBA`] (`max`: the cap in bytes).
fn fits(w: u32, h: u32, max: u64) -> bool {
    w > 0 && h > 0 && u64::from(w) * u64::from(h) <= max / 4
}

// Expand ordinary RGB photos into the final buffer as their rows arrive.
// Avoid zeroing a full RGBA image first. Very short strips stay on the
// full decoder so that a scratch row never costs a substantial image copy.
fn rgb_png(bytes: &[u8], max: u64) -> Result<Option<image::RgbaImage>, nodalia_raster::png::decode::Error> {
    use nodalia_raster::encode::Layout;
    use nodalia_raster::png::decode::{Error, Rows, header};
    let info = header(bytes)?;
    if info.interlaced || info.deep || info.layout != Layout::Rgb || info.height < 16 {
        return Ok(None);
    }
    let mut rows = Rows::progressive(bytes, max / 4, MAX_RGBA)?;
    let (w, h) = rows.dimensions();
    let mut pixels = Vec::new();
    pixels.try_reserve_exact((w as usize).checked_mul(h as usize).ok_or(Error::Limit)?).map_err(|_| Error::Limit)?;
    let mut line = Vec::new();
    line.try_reserve_exact(rows.row_bytes()).map_err(|_| Error::Limit)?;
    line.resize(rows.row_bytes(), 0);
    while rows.read_row(&mut line)? {
        pixels.extend(line.as_chunks::<3>().0.iter().map(|&[r, g, b]| [r, g, b, 255]));
    }
    image::RgbaImage::from_raw(w, h, pixels.into_flattened()).map(Some).ok_or(Error::Invalid)
}

/// Decode a bitmap to straight RGBA8. The output budget is in bytes and is
/// capped at the renderer's 512 MiB ceiling. Vector graphics are excluded.
pub fn decode_raster(bytes: &[u8], max: u64) -> Option<image::RgbaImage> {
    let max = max.min(MAX_RGBA);
    if bytes.starts_with(b"GIF8") {
        let limits = gif::Limits { max_pixels: max / 4, max_frames: 1, max_total_pixels: max / 4 };
        let reader = gif::Decoder::new(bytes, limits).ok()?;
        let (w, h) = reader.dimensions();
        return image::RgbaImage::from_raw(w, h, reader.into_first_rgba8().ok()?);
    }
    if bytes.starts_with(b"BM") {
        use nodalia_raster::decode::{Decoder, Error};
        match Decoder::bmp(bytes) {
            Ok(reader) => {
                let (w, h) = reader.dimensions();
                return image::RgbaImage::from_raw(w, h, reader.rgba8(max).ok()?);
            }
            Err(Error::Unsupported) => {}
            Err(_) => return None,
        }
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        use nodalia_raster::png::decode::{Decoder, Error};
        match rgb_png(bytes, max) {
            Ok(Some(picture)) => return Some(picture),
            Ok(None) | Err(Error::Unsupported) => {}
            Err(_) => return None,
        }
        match Decoder::new(bytes, max / 4, MAX_RGBA) {
            Ok(reader) => {
                let (w, h) = reader.dimensions();
                return image::RgbaImage::from_raw(w, h, reader.rgba8(max).ok()?);
            }
            Err(Error::Unsupported) => {}
            Err(_) => return None,
        }
    }
    // The pinned JPEG decoder requires the first progressive component
    // to have the highest horizontal and vertical sampling factors.
    if nodalia_raster::jpeg::progressive_finer_than_first(bytes) {
        return None;
    }
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    if let Ok((w, h)) = reader.into_dimensions()
        && !fits(w, h, max)
    {
        return None;
    }
    let img = image::load_from_memory(bytes).ok()?;
    if !fits(img.width(), img.height(), max) {
        return None;
    }
    Some(img.into_rgba8())
}

/// Read the stored pixel dimensions without applying display density.
/// A valid header still needs pixel validation through [`decode_raster`].
pub fn raster_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.starts_with(b"GIF8") {
        return gif::dimensions(bytes).ok();
    }
    if bytes.starts_with(b"BM") {
        use nodalia_raster::decode::{Decoder, Error};
        match Decoder::bmp(bytes) {
            Ok(reader) => return Some(reader.dimensions()),
            Err(Error::Unsupported) => {}
            Err(_) => return None,
        }
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        use nodalia_raster::png::decode::{Error, header};
        match header(bytes) {
            Ok(info) => return Some((info.width, info.height)),
            Err(Error::Unsupported) => {} // Animated PNG or an extension that needs the compatibility reader.
            Err(_) => return None,
        }
    }
    image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?.into_dimensions().ok()
}

/// A raster picture's own size in 96-dpi pixels (so 0.75 pt each), read from its header: its
/// pixel size, scaled by the resolution it records (PNG `pHYs`, JPEG JFIF density) when that
/// isn't 96 dpi, as PowerPoint sizes pictures; an SVG's own width and height. `None` for metafiles
/// and anything unreadable.
pub fn natural_size(bytes: &[u8]) -> Option<(f64, f64)> {
    if crate::metafile::is_metafile(bytes) {
        return None;
    }
    if let Some(svg) = crate::svgpic::svg_bytes(bytes) {
        return crate::svgpic::natural_size(&svg);
    }
    let (w, h) = raster_dimensions(bytes)?;
    if w == 0 || h == 0 {
        return None;
    }
    let (dx, dy) = dpi(bytes).unwrap_or((96.0, 96.0));
    Some((w as f64 * 96.0 / dx, h as f64 * 96.0 / dy))
}

/// The resolution (whole dots per inch across and down) a PNG or JPEG records, when it records
/// one in a plausible range.
pub fn dpi(bytes: &[u8]) -> Option<(f64, f64)> {
    let (x, y) = nodalia_raster::png::dpi(bytes).or_else(|| nodalia_raster::jpeg::dpi(bytes))?;
    let whole = |value: f64| (10.0..=10_000.0).contains(&value).then(|| value.round());
    Some((whole(x)?, whole(y)?))
}

/// Keep the encoder's allocation and any density the image already carries.
pub(crate) fn stamp_png_dpi(mut png: Vec<u8>, dpi: f64) -> Vec<u8> {
    if (1.0..=10_000.0).contains(&dpi) {
        nodalia_raster::png::insert_dpi(&mut png, dpi);
    }
    png
}

/// Whether `bytes` decode at all, remembered like any other decode so a vector that can't be drawn
/// is tried once and not on every frame.
pub fn decodes(bytes: &Arc<Vec<u8>>) -> bool {
    decode_for(bytes, 16.0, &PictureAdjust::default()).is_some()
}

/// A premultiplied pixmap of the picture, downsampled so its longer side is near `want` px.
pub fn decode_for(bytes: &Arc<Vec<u8>>, want: f64, adj: &PictureAdjust) -> Option<Arc<Pixmap>> {
    let addr = Arc::as_ptr(bytes) as usize;
    if with(|c| c.is_bad(addr, bytes)) {
        return None;
    }
    // Power-of-two size buckets so zooming doesn't re-decode every frame.
    let bucket = (want.max(16.0).log2().ceil() as u32).min(15);
    let key = (addr, bucket, adjust_key(adj));
    if let Some(pm) = with(|c| {
        c.clock += 1;
        let clock = c.clock;
        c.map.get_mut(&key).map(|e| {
            e.stamp = clock;
            e.pm.clone()
        })
    }) {
        return Some(pm);
    }
    let target = 1u32 << bucket;
    let Some(pm) = placed_pixmap(bytes, target, adj) else {
        with(|c| c.mark_bad(addr, bytes));
        return None;
    };
    let (w, h) = (pm.width(), pm.height());
    with(|c| {
        c.clock += 1;
        let n = w as usize * h as usize * 4;
        c.bytes += n;
        c.map.insert(key, Entry { _bytes: bytes.clone(), pm: pm.clone(), stamp: c.clock });
        while c.bytes > BUDGET && c.map.len() > 1 {
            let Some(oldest) = c.map.iter().min_by_key(|(_, e)| e.stamp).map(|(k, _)| *k) else { break };
            if let Some(e) = c.map.remove(&oldest) {
                c.bytes = c.bytes.saturating_sub(e.pm.width() as usize * e.pm.height() as usize * 4);
            }
        }
    });
    Some(pm)
}

fn needs_resize(w: u32, h: u32, target: u32) -> bool {
    w.max(h) > target.max(16) && w.max(h) > 4096.min(target * 2)
}

fn fit_long_side(w: u32, h: u32, target: u32) -> (u32, u32) {
    let k = target as f64 / w.max(h) as f64;
    (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1))
}

// For non-interlaced slides, reduce the picture as it is inflated. A short
// strip costs less as resident pixels than as several floating point rows.
// Keep the full decoder for Adam7, extensions and very wide coordinates.
fn slide_png(bytes: &[u8], target: u32) -> Result<Option<image::RgbaImage>, nodalia_raster::png::decode::Error> {
    use nodalia_raster::png::decode::{Error, Rows, header};
    let info = header(bytes)?;
    let (w, h) = (info.width, info.height);
    if info.interlaced || h < 16 || w.max(h) > 1 << 22 || !needs_resize(w, h, target) {
        return Ok(None);
    }
    let rows = Rows::progressive(bytes, MAX_RGBA / 4, MAX_RGBA)?;
    let (nw, nh) = fit_long_side(w, h, target);
    let data = nodalia_raster::reduce::triangle_png_rgba8(rows, (nw, nh))?;
    image::RgbaImage::from_raw(nw, nh, data).map(Some).ok_or(Error::Invalid)
}

/// The cached surface can be the only full-size pixel allocation for static
/// PNGs and supported Windows BMPs. Resizing still needs straight channels for the triangle filter.
fn placed_pixmap(bytes: &[u8], target: u32, adj: &PictureAdjust) -> Option<Arc<Pixmap>> {
    use nodalia_raster::png::decode::{Decoder, Error};
    if bytes.len() > 512 << 20 {
        return None;
    }
    if bytes.starts_with(b"BM")
        && let Ok(reader) = nodalia_raster::decode::Decoder::bmp(bytes)
    {
        let (w, h) = reader.dimensions();
        if !fits(w, h, MAX_RGBA) {
            return None;
        }
        if !needs_resize(w, h, target) {
            // Validate every source row before allocating a slide surface.
            reader.check_payload().ok()?;
            let mut pm = Pixmap::new(w.try_into().ok()?, h.try_into().ok()?);
            reader.read_rgba8_into(pm.data_as_u8_slice_mut()).ok()?;
            // RGB sources are already opaque. Colour keys and inverted alpha
            // still need the straight samples before premultiplication.
            if reader.layout() != nodalia_raster::encode::Layout::Rgb || !unadjusted(adj) {
                finish_straight(&mut pm, adj);
            }
            pm.recompute_may_have_transparency();
            return Some(Arc::new(pm));
        }
    }
    let mut img = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        match slide_png(bytes, target) {
            Ok(Some(mut img)) => {
                apply_adjust(&mut img, adj);
                return pixmap(&img);
            }
            Ok(None) | Err(Error::Unsupported) => {}
            Err(_) => return None,
        }
        match Decoder::new(bytes, MAX_RGBA / 4, MAX_RGBA) {
            Ok(reader) => {
                let (w, h) = reader.dimensions();
                if !needs_resize(w, h, target) {
                    return png_surface(&reader, adj);
                }
                image::RgbaImage::from_raw(w, h, reader.rgba8(MAX_RGBA).ok()?)?
            }
            Err(Error::Unsupported) => decode_at(bytes, target)?,
            Err(_) => return None,
        }
    } else {
        decode_at(bytes, target)?
    };
    let (w, h) = img.dimensions();
    if needs_resize(w, h, target) {
        let (nw, nh) = fit_long_side(w, h, target);
        img = reduced(&img, nw, nh)?;
    }
    apply_adjust(&mut img, adj);
    pixmap(&img)
}

// Keep straight channels until after the slide's colour and alpha adjustments.
// GIF frames and still pictures share the same single-row intermediate.
fn reduced(src: &image::RgbaImage, w: u32, h: u32) -> Option<image::RgbaImage> {
    if src.width().max(src.height()) > 1 << 22 {
        // Beyond the range of the scanline filter's pixel centres.
        return Some(image::imageops::resize(src, w, h, image::imageops::FilterType::Triangle));
    }
    let bytes = nodalia_raster::reduce::triangle_rgba8(src, src.dimensions(), (w, h)).ok()?;
    image::RgbaImage::from_raw(w, h, bytes)
}

fn png_surface(reader: &nodalia_raster::png::decode::Decoder<'_>, adj: &PictureAdjust) -> Option<Arc<Pixmap>> {
    let (w, h) = reader.dimensions();
    let mut pm = Pixmap::new(w.try_into().ok()?, h.try_into().ok()?);
    if unadjusted(adj) {
        reader.read_premultiplied_rgba8_into(pm.data_as_u8_slice_mut()).ok()?;
    } else {
        // Keep hidden colour until alpha inversion and colour-keying are complete.
        let data = pm.data_as_u8_slice_mut();
        reader.read_rgba8_into(data).ok()?;
        finish_straight(&mut pm, adj);
    }
    pm.recompute_may_have_transparency();
    Some(Arc::new(pm))
}

fn finish_straight(pm: &mut Pixmap, adj: &PictureAdjust) {
    apply_adjust(pm.data_as_u8_slice_mut(), adj);
    for p in pm.data_mut() {
        *p = premultiply([p.r, p.g, p.b, p.a]);
    }
}

fn premultiply([r, g, b, a]: [u8; 4]) -> vello_cpu::color::PremulRgba8 {
    let m = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
    vello_cpu::color::PremulRgba8 { r: m(r), g: m(g), b: m(b), a }
}

/// Straight RGBA to a premultiplied pixmap.
fn pixmap(img: &image::RgbaImage) -> Option<Arc<Pixmap>> {
    let (w, h) = img.dimensions();
    if w > u16::MAX as u32 || h > u16::MAX as u32 {
        return None;
    }
    let data = img.pixels().map(|p| premultiply(p.0)).collect();
    Some(Arc::new(Pixmap::from_parts(data, w as u16, h as u16)))
}

/// Keep the reader's canvas intact for later subframes. Adjust only the display copy.
fn gif_surface(rgba: &[u8], from: (u32, u32), to: (u32, u32), adj: &PictureAdjust) -> Option<Arc<Pixmap>> {
    let (w, h) = to;
    if from != to {
        let samples = nodalia_raster::reduce::triangle_rgba8(rgba, from, to).ok()?;
        let mut img = image::RgbaImage::from_raw(w, h, samples)?;
        apply_adjust(&mut img, adj);
        return pixmap(&img);
    }
    let mut pm = Pixmap::new(w.try_into().ok()?, h.try_into().ok()?);
    pm.data_as_u8_slice_mut().copy_from_slice(rgba);
    // GIF composition yields only opaque colours or transparent black.
    if !unadjusted(adj) {
        finish_straight(&mut pm, adj);
    }
    pm.recompute_may_have_transparency();
    Some(Arc::new(pm))
}

/// A still has no animation. Keep complete frames if a later image is broken or over budget.
fn decode_anim(bytes: &[u8], adj: &PictureAdjust) -> Option<Anim> {
    let limits = gif::Limits { max_pixels: GIF_MAX_CANVAS, max_frames: GIF_MAX_FRAMES, max_total_pixels: GIF_MAX_TOTAL_CANVAS_PIXELS };
    let mut dec = gif::Decoder::new(bytes, limits).ok()?;
    let (w, h) = dec.dimensions();
    let target = if w.max(h) > GIF_SIDE { fit_long_side(w, h, GIF_SIDE) } else { (w, h) };
    let capacity = GIF_BUDGET / (target.0 as usize * target.1 as usize * 4);
    let (mut frames, mut ends, mut t) = (Vec::new(), Vec::new(), 0.0);
    while frames.len() < capacity {
        let frame = match dec.next_frame() {
            Ok(Some(frame)) => frame,
            Ok(None) => break,
            Err(error) => {
                log::info!("animated GIF: keeping its first {} frames ({error:?})", frames.len());
                break;
            }
        };
        // Like browsers, display delays of 10 ms or less for 100 ms.
        t += if frame.delay_cs <= 1 { 0.1 } else { f64::from(frame.delay_cs) / 100.0 };
        frames.push(gif_surface(frame.rgba, (w, h), target, adj)?);
        ends.push(t);
    }
    (frames.len() > 1).then_some(Anim { frames, ends })
}

/// The decoded animation of GIF bytes, once per bytes and adjustments.
fn anim(bytes: &Arc<Vec<u8>>, adj: &PictureAdjust) -> Option<Arc<Anim>> {
    if !bytes.starts_with(b"GIF8") {
        return None;
    }
    let key = (Arc::as_ptr(bytes) as usize, adjust_key(adj));
    let hit = with(|c| {
        c.clock += 1;
        let clock = c.clock;
        c.anims.get_mut(&key).map(|e| {
            e.2 = clock;
            e.1.clone()
        })
    });
    if let Some(a) = hit {
        return a;
    }
    let a = decode_anim(bytes, adj).map(Arc::new);
    with(|c| {
        // Make room by dropping the least recently used animations, not every one of them, so a
        // slide whose animations overflow the cache does not decode all of them again each frame.
        let new = a.as_ref().map_or(0, |a| a.bytes());
        loop {
            let held: usize = c.anims.values().filter_map(|e| e.1.as_ref()).map(|a| a.bytes()).sum();
            if held + new <= GIF_CACHE_BUDGET && c.anims.len() < 64 {
                break;
            }
            let Some(oldest) = c.anims.iter().min_by_key(|(_, e)| e.2).map(|(k, _)| *k) else { break };
            c.anims.remove(&oldest);
        }
        c.clock += 1;
        let clock = c.clock;
        c.anims.insert(key, (bytes.clone(), a.clone(), clock));
    });
    a
}

/// For an animated GIF: the frame showing `t` seconds into its (looping) play and the seconds until
/// the next frame. `None` for anything else.
pub fn gif_frame(bytes: &Arc<Vec<u8>>, adj: &PictureAdjust, t: f64) -> Option<(usize, f64)> {
    anim(bytes, adj).map(|a| a.at(t))
}

/// The frame of an animated GIF at `t` seconds.
pub(crate) fn gif_pixmap(bytes: &Arc<Vec<u8>>, adj: &PictureAdjust, t: f64) -> Option<Arc<Pixmap>> {
    let a = anim(bytes, adj)?;
    a.frames.get(a.at(t).0).cloned()
}

fn unadjusted(a: &PictureAdjust) -> bool {
    a.brightness == 0.0
        && a.contrast == 0.0
        && a.saturation.unwrap_or(1.0) == 1.0
        && !a.grayscale
        && a.clear_color.is_none()
        && a.duotone.is_none()
        && a.bilevel.is_none()
        && !a.alpha_inv
}

fn apply_adjust(img: &mut [u8], a: &PictureAdjust) {
    if unadjusted(a) {
        return;
    }
    let sat = a.saturation.unwrap_or(1.0);
    let duo = duotone_rgb(a);
    let b = a.brightness.clamp(-1.0, 1.0) * 255.0;
    let c = a.contrast.clamp(-1.0, 1.0);
    let cf = if c >= 0.0 { 1.0 / (1.0 - c * 0.99) } else { 1.0 + c };
    for p in img.as_chunks_mut::<4>().0 {
        if let Some(cc) = a.clear_color
            && (p[0] as i32 - cc.r as i32).abs() < 8
            && (p[1] as i32 - cc.g as i32).abs() < 8
            && (p[2] as i32 - cc.b as i32).abs() < 8
        {
            p[3] = 0;
            continue;
        }
        let mut rgb = [p[0] as f64, p[1] as f64, p[2] as f64];
        let y = luma(rgb);
        let s = if a.grayscale { 0.0 } else { sat };
        for v in &mut rgb {
            *v = y + (*v - y) * s;
            // Measured on PowerPoint's export of grey ramps: contrast scales about mid-grey by
            // `cf`, and brightness adds b · 255 scaled by (1 + cf) / 2 (half of it is applied
            // before the contrast stretch, half after): +40% bright, +40% contrast maps 0 to 54.
            *v = (*v - 127.5) * cf + 127.5 + b * (1.0 + cf) / 2.0;
        }
        // Duotone: the pixel's luminance picks a colour between the dark and the light one.
        if let Some((d, l)) = duo {
            let t = (luma(rgb) / 255.0).clamp(0.0, 1.0);
            rgb =
                [d.r as f64 + (l.r as f64 - d.r as f64) * t, d.g as f64 + (l.g as f64 - d.g as f64) * t, d.b as f64 + (l.b as f64 - d.b as f64) * t];
        }
        // Black and white: white where the luminance reaches the threshold.
        if let Some(t) = a.bilevel {
            let v = if luma(rgb) >= t * 255.0 { 255.0 } else { 0.0 };
            rgb = [v; 3];
        }
        for (i, v) in rgb.iter().enumerate() {
            if let Some(ch) = p.get_mut(i) {
                *ch = v.round().clamp(0.0, 255.0) as u8;
            }
        }
        if a.alpha_inv {
            p[3] = 255 - p[3];
        }
    }
}

/// Luminance as PowerPoint weighs it for grayscale, black-and-white and duotone pictures
/// (measured: Rec. 709 weights on the stored values; pure red greys to 54, green to 182).
fn luma(rgb: [f64; 3]) -> f64 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    #[test]
    fn raster_size_checks_do_not_wrap_at_extreme_dimensions() {
        assert!(!fits(u32::MAX, u32::MAX, u64::MAX));
        assert!(fits(2, 3, 24));
        assert!(!fits(2, 3, 23));
    }

    #[test]
    fn rle_bitmap_surface_keeps_skipped_pixels_opaque_until_adjusted() {
        let mut bmp = nodalia_raster::bmp::indexed(3, 1, &[1, 1, 0], &[[7, 9, 10], [2, 4, 6]]).expect("fixture");
        bmp[30] = 1;
        bmp[62..].copy_from_slice(&[2, 1, 0, 1]);
        assert_eq!(raster_dimensions(&bmp[..62]), Some((3, 1)));
        assert!(decode_raster(&bmp, 11).is_none());
        let pm = placed_pixmap(&bmp, 16, &PictureAdjust::default()).expect("RLE8 surface");
        assert_eq!(pm.data_as_u8_slice(), &[2, 4, 6, 255, 2, 4, 6, 255, 0, 0, 0, 255]);
        let inv = PictureAdjust { alpha_inv: true, ..Default::default() };
        assert_eq!(placed_pixmap(&bmp, 16, &inv).expect("inverted").data_as_u8_slice(), &[0; 12]);
        bmp[62] = 4;
        assert!(placed_pixmap(&bmp, 16, &inv).is_none());
    }

    #[test]
    fn bitmap_surface_applies_adjustments_before_premultiplying() {
        let pixels = [255, 50, 12, 0, 0, 48, 255, 128, 200, 100, 10, 255];
        let bmp = nodalia_raster::bmp::samples8(3, 1, nodalia_raster::encode::Layout::Rgba, &pixels).expect("fixture");
        assert_eq!(raster_dimensions(&bmp[..122]), Some((3, 1)));
        assert_eq!(decode_raster(&bmp, 12).expect("fits").as_raw(), &pixels);
        assert!(decode_raster(&bmp, 11).is_none());
        for adj in [PictureAdjust::default(), PictureAdjust { alpha_inv: true, ..Default::default() }] {
            let pm = placed_pixmap(&bmp, 16, &adj).expect("bitmap");
            let mut reference = image::RgbaImage::from_raw(3, 1, pixels.to_vec()).expect("pixels");
            apply_adjust(&mut reference, &adj);
            assert_eq!(pm.data_as_u8_slice(), pixmap(&reference).expect("reference").data_as_u8_slice());
            assert!(placed_pixmap(&bmp[..bmp.len() - 1], 16, &adj).is_none());
        }
    }

    #[test]
    fn rgb_rows_expand_into_the_final_buffer_only_after_validation() {
        use nodalia_raster::encode::{Color, Layout, samples8};
        let rgb: Vec<u8> = (0..37 * 17 * 3).map(|i| (i * 13) as u8).collect();
        let png = samples8(37, 17, Layout::Rgb, &rgb, Color::Untagged).expect("fixture");
        let cap = 37 * 17 * 4;
        let img = rgb_png(&png, cap).expect("valid").expect("row path");
        assert_eq!(img, image::load_from_memory(&png).expect("reference").into_rgba8());
        assert!(decode_raster(&png, cap - 1).is_none());
        assert!(decode_raster(&png[..png.len() - 12], cap).is_none());
        let mut damaged = png;
        let crc = damaged.len() - 13;
        damaged[crc] ^= 1;
        assert!(decode_raster(&damaged, cap).is_none());
    }

    #[test]
    fn png_render_converts_sixteen_bit_gray_alpha_at_the_output_budget() {
        use nodalia_raster::encode::{Color, Layout, samples16};
        let png = samples16(2, 1, Layout::GrayAlpha, &[128, 0, 129, 65535], Color::Untagged).expect("fixture");
        assert_eq!(decode_raster(&png, 8).expect("fits").as_raw(), &[0, 0, 0, 0, 1, 1, 1, 255]);
        assert!(decode_raster(&png, 7).is_none());
        assert!(decode_raster(&png[..png.len() - 12], 8).is_none());
    }

    #[test]
    fn png_surface_applies_adjustments_before_premultiplying() {
        use nodalia_raster::encode::{Color, rgba8};
        let pixels = [255, 50, 12, 0, 0, 48, 255, 128, 200, 100, 10, 255];
        let png = rgba8(3, 1, &pixels, Color::Untagged).expect("fixture");
        let plain = placed_pixmap(&png, 16, &PictureAdjust::default()).expect("surface");
        assert_eq!(plain.data_as_u8_slice(), &[0, 0, 0, 0, 0, 24, 128, 128, 200, 100, 10, 255]);
        let adj = PictureAdjust { alpha_inv: true, ..Default::default() };
        let pm = placed_pixmap(&png, 16, &adj).expect("inverted");
        assert_eq!(pm.data_as_u8_slice(), &[255, 50, 12, 255, 0, 24, 127, 127, 0, 0, 0, 0]);
        assert!(pm.may_have_transparency());
        assert!(placed_pixmap(&png[..png.len() - 12], 16, &adj).is_none());
        let mut damaged = png;
        let payload = damaged.windows(4).position(|w| w == b"IDAT").expect("data chunk") + 4;
        damaged[payload] ^= 1;
        assert!(placed_pixmap(&damaged, 16, &adj).is_none());
    }

    #[test]
    fn slide_reduction_matches_triangle_before_alpha_inversion() {
        let src = image::RgbaImage::from_fn(53, 17, |x, y| image::Rgba([(x * 5) as u8, (y * 9) as u8, 201, (x * y) as u8]));
        let adj = PictureAdjust { alpha_inv: true, ..Default::default() };
        let png = nodalia_raster::encode::rgba8(53, 17, &src, nodalia_raster::encode::Color::Untagged).expect("picture");
        let mut reference = image::imageops::resize(&src, 16, 5, image::imageops::FilterType::Triangle);
        assert_eq!(reduced(&src, 16, 5).as_ref(), Some(&reference));
        apply_adjust(&mut reference, &adj);
        let actual = placed_pixmap(&png, 16, &adj).expect("reduced");
        assert_eq!(actual.data_as_u8_slice(), pixmap(&reference).expect("reference").data_as_u8_slice());
    }

    #[test]
    fn slide_png_streams_reductions_and_rejects_damaged_tails() {
        use nodalia_raster::encode::{Color, Layout, samples16};
        let words = (0..65 * 43 * 2).map(|i| (i * 1093) as u16).collect::<Vec<_>>();
        let mut png = samples16(65, 43, Layout::GrayAlpha, &words, Color::Untagged).expect("picture");
        let original = decode_raster(&png, MAX_RGBA).expect("resident");
        let expected = reduced(&original, 16, 11).expect("triangle");
        assert_eq!(slide_png(&png, 16).expect("stream"), Some(expected));
        assert!(slide_png(&png, 64).expect("full size").is_none());
        let tail = png.len() - 13;
        png[tail] ^= 1;
        assert!(slide_png(&png, 16).is_err());
        assert!(placed_pixmap(&png, 16, &PictureAdjust::default()).is_none());
    }

    #[test]
    fn png_surface_obeys_the_existing_resize_threshold() {
        let adj = PictureAdjust::default();
        for (width, expected) in [(32, 32), (33, 16)] {
            let png = grey_png(width, 4);
            let pm = placed_pixmap(&png, 16, &adj).expect("picture");
            assert_eq!(pm.width(), expected);
            if width == 32 {
                assert!(!pm.may_have_transparency());
            }
            assert!(pm.data_as_u8_slice().as_chunks::<4>().0.iter().all(|p| *p == [90, 90, 90, 255]));
        }
    }

    #[test]
    fn png_placement_reads_the_header_and_preserves_physical_size() {
        let mut png = stamp_png_dpi(grey_png(80, 40), 192.0);
        let start = png.windows(4).position(|w| w == b"IDAT").expect("image data") + 4;
        let size = natural_size(&png[..start]).expect("dimensions before pixels");
        assert!((size.0 - 40.0).abs() < 0.01 && (size.1 - 20.0).abs() < 0.01);
        assert!(decode_raster(&png[..start], MAX_RGBA).is_none());
        png[29] ^= 1; // IHDR checksum
        assert!(natural_size(&png).is_none());
    }

    fn grey_png(w: u32, h: u32) -> Vec<u8> {
        let img = image::GrayImage::from_pixel(w, h, image::Luma([90]));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).expect("encode");
        out.into_inner()
    }

    /// A two-frame GIF whose first pixel is `n`, so each one has its own bytes.
    fn gif(n: u8) -> Arc<Vec<u8>> {
        use image::codecs::gif::GifEncoder;
        let frame = |c: u8| image::Frame::new(image::RgbaImage::from_pixel(2, 2, image::Rgba([n, c, 0, 255])));
        let mut out = Vec::new();
        GifEncoder::new(&mut out).encode_frames([frame(0), frame(255)]).expect("encode");
        Arc::new(out)
    }

    #[test]
    fn a_full_animation_cache_drops_the_oldest_entry_not_all_of_them() {
        let adj = PictureAdjust::default();
        let gifs: Vec<_> = (0..70).map(gif).collect();
        for g in &gifs {
            assert!(anim(g, &adj).is_some());
        }
        let (len, newest) = with(|c| (c.anims.len(), c.anims.contains_key(&(Arc::as_ptr(&gifs[69]) as usize, adjust_key(&adj)))));
        assert!(newest && len >= 32, "{len} cached");
    }

    #[test]
    fn rgba_conversion_is_refused_past_the_cap() {
        let png = grey_png(100, 50);
        let rgba = 100 * 50 * 4;
        assert!(decode_raster(&png, rgba - 1).is_none(), "grey decodes small, its RGBA does not fit");
        let img = decode_raster(&png, rgba).expect("fits exactly");
        assert_eq!(img.dimensions(), (100, 50));
        // A picture whose header claims a huge size is refused.
        let mut huge = png.clone();
        huge[16..20].copy_from_slice(&60_000u32.to_be_bytes());
        huge[20..24].copy_from_slice(&60_000u32.to_be_bytes());
        assert!(decode_raster(&huge, MAX_RGBA).is_none());
        assert!(!fits(60_000, 60_000, MAX_RGBA) && fits(8192, 8192, MAX_RGBA));
    }

    #[test]
    fn failed_sources_are_bounded_and_released() {
        let mut c = Cache::default();
        let srcs: Vec<Arc<Vec<u8>>> = (0..BAD_MAX + 50).map(|i| Arc::new(vec![i as u8; 1000])).collect();
        for s in &srcs {
            c.mark_bad(Arc::as_ptr(s) as usize, s);
        }
        assert_eq!(c.bad.len(), BAD_MAX);
        assert_eq!(c.bad_bytes, BAD_MAX * 1000);
        // The oldest were forgotten and their bytes released; the newest are still known.
        assert_eq!(Arc::strong_count(&srcs[0]), 1);
        assert!(!c.is_bad(Arc::as_ptr(&srcs[0]) as usize, &srcs[0]));
        let last = srcs.last().expect("source");
        assert!(c.is_bad(Arc::as_ptr(last) as usize, last));
        // The byte budget holds too, and an input larger than it isn't kept at all.
        let big = Arc::new(vec![0u8; BAD_BUDGET / 2 + 1]);
        c.mark_bad(Arc::as_ptr(&big) as usize, &big);
        let big2 = Arc::new(vec![1u8; BAD_BUDGET / 2 + 1]);
        c.mark_bad(Arc::as_ptr(&big2) as usize, &big2);
        assert!(c.bad_bytes <= BAD_BUDGET);
        assert_eq!(Arc::strong_count(&big), 1);
        let huge = Arc::new(vec![0u8; BAD_BUDGET + 1]);
        c.mark_bad(Arc::as_ptr(&huge) as usize, &huge);
        assert_eq!(Arc::strong_count(&huge), 1);
    }

    #[test]
    fn invalid_pictures_fail_and_valid_ones_still_decode_and_cache() {
        let bad = Arc::new(b"not a picture at all".to_vec());
        assert!(decode_for(&bad, 64.0, &PictureAdjust::default()).is_none());
        assert!(decode_for(&bad, 64.0, &PictureAdjust::default()).is_none());
        let good = Arc::new(grey_png(20, 10));
        let a = decode_for(&good, 64.0, &PictureAdjust::default()).expect("decodes");
        let b = decode_for(&good, 64.0, &PictureAdjust::default()).expect("cached");
        assert!(Arc::ptr_eq(&a, &b));
        assert_eq!((a.width(), a.height()), (20, 10));
    }

    #[test]
    fn duotone_maps_luminance_between_its_two_colours() {
        use lamina_color::Rgba;
        use lamina_model::style::ColorRef;
        let mut img = image::RgbaImage::from_fn(3, 1, |x, _| image::Rgba([[0, 0, 0, 255], [128, 128, 128, 200], [255, 255, 255, 255]][x as usize]));
        let adj =
            PictureAdjust { duotone: Some((ColorRef::rgb(Rgba::rgb(100, 40, 0)), ColorRef::rgb(Rgba::rgb(250, 240, 200)))), ..Default::default() };
        apply_adjust(&mut img, &adj);
        assert_eq!(img.get_pixel(0, 0).0, [100, 40, 0, 255], "black takes the dark colour");
        assert_eq!(img.get_pixel(2, 0).0, [250, 240, 200, 255], "white takes the light colour");
        let mid = img.get_pixel(1, 0).0;
        assert!((mid[0] as i32 - 175).abs() <= 1 && (mid[1] as i32 - 140).abs() <= 1 && (mid[2] as i32 - 100).abs() <= 1, "{mid:?}");
        assert_eq!(mid[3], 200, "alpha is kept");
        // Different duotones are cached separately.
        let other = PictureAdjust { duotone: Some((ColorRef::rgb(Rgba::rgb(0, 0, 0)), ColorRef::rgb(Rgba::rgb(255, 0, 0)))), ..Default::default() };
        assert_ne!(adjust_key(&adj), adjust_key(&other));
        assert_ne!(adjust_key(&adj), adjust_key(&PictureAdjust::default()));
    }

    #[test]
    fn brightness_and_contrast_map_greys_like_powerpoint() {
        // Grey levels PowerPoint's export gives for inputs 0, 32, 64, 96 (and 128, 160).
        let run = |b: f64, c: f64, input: &[u8]| -> Vec<u8> {
            let mut img = image::RgbaImage::from_fn(input.len() as u32, 1, |x, _| {
                let v = input[x as usize];
                image::Rgba([v, v, v, 255])
            });
            apply_adjust(&mut img, &PictureAdjust { brightness: b, contrast: c, ..Default::default() });
            img.pixels().map(|p| p[0]).collect()
        };
        let near = |got: Vec<u8>, want: &[u8]| got.iter().zip(want).all(|(g, w)| (*g as i32 - *w as i32).abs() <= 5);
        assert!(near(run(0.4, 0.4, &[0, 32, 64, 96]), &[54, 105, 157, 210]), "{:?}", run(0.4, 0.4, &[0, 32, 64, 96]));
        assert!(near(run(0.4, -0.4, &[0, 32, 64, 96]), &[133, 152, 171, 190]));
        assert!(near(run(-0.4, 0.4, &[128, 160, 192]), &[0, 45, 97]));
        assert!(near(run(0.0, -0.8, &[0, 128, 255]), &[102, 127, 152]));
    }

    #[test]
    fn grayscale_black_and_white_and_inverted_alpha_like_powerpoint() {
        let swatches = [[255u8, 0, 0], [0, 255, 0], [0, 0, 255], [200, 100, 50], [60, 160, 110], [120, 120, 130]];
        let run = |adj: PictureAdjust| -> Vec<[u8; 4]> {
            let mut img = image::RgbaImage::from_fn(swatches.len() as u32, 1, |x, _| {
                let c = swatches[x as usize];
                image::Rgba([c[0], c[1], c[2], 200])
            });
            apply_adjust(&mut img, &adj);
            img.pixels().map(|p| p.0).collect()
        };
        // PowerPoint's export of these swatches in grayscale: 54, 182, 18, 117, 135, 120.
        let g = run(PictureAdjust { grayscale: true, ..Default::default() });
        for (got, want) in g.iter().zip([54u8, 182, 18, 117, 135, 120]) {
            assert!((got[0] as i32 - want as i32).abs() <= 1 && got[0] == got[1] && got[1] == got[2], "{got:?} vs {want}");
        }
        // Black and white at 50%: only green and the light green reach mid-grey.
        let bw: Vec<u8> = run(PictureAdjust { bilevel: Some(0.5), ..Default::default() }).iter().map(|p| p[0]).collect();
        assert_eq!(bw, [0, 255, 0, 0, 255, 0]);
        // Inverted alpha: 200 becomes 55.
        assert!(run(PictureAdjust { alpha_inv: true, ..Default::default() }).iter().all(|p| p[3] == 55));
    }

    #[test]
    fn opposite_brightness_and_contrast_are_cached_apart() {
        let a = PictureAdjust { brightness: 0.4, contrast: 0.4, ..Default::default() };
        let b = PictureAdjust { brightness: -0.4, contrast: -0.4, ..Default::default() };
        assert_ne!(adjust_key(&a), adjust_key(&b));
        let c = PictureAdjust { brightness: 0.4, contrast: -0.4, ..Default::default() };
        let d = PictureAdjust { brightness: -0.4, contrast: 0.4, ..Default::default() };
        assert_ne!(adjust_key(&c), adjust_key(&d));
        assert_eq!(adjust_key(&a), adjust_key(&a.clone()));
    }

    #[test]
    fn gif_still_preserves_hidden_colour_and_checks_the_exact_byte_limit() {
        let bytes = b"GIF89a\x01\0\x01\0\x80\0\0\x11\x22\x33\x44\x55\x66\x21\xf9\x04\x01\0\0\0\0\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x44\x01\0;";
        assert_eq!(natural_size(&bytes[..19]), Some((1.0, 1.0)));
        assert!(decode_raster(&bytes[..19], 4).is_none());
        assert!(decode_raster(bytes, 3).is_none());
        assert_eq!(decode_raster(bytes, 4).expect("still").into_raw(), [17, 34, 51, 0]);
        assert!(decode_anim(bytes, &PictureAdjust::default()).is_none());
    }

    #[test]
    fn gif_adjustments_leave_the_next_partial_frame_and_timing_intact() {
        let mut bytes = b"GIF89a\x02\0\x01\0\x80\0\0\xff\0\0\0\0\xff".to_vec();
        for (x, delay, code) in [(0, 1, 0x44), (1, 7, 0x4c)] {
            bytes.extend_from_slice(&[0x21, 0xf9, 4, 4, delay, 0, 0, 0, 0x2c, x, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, code, 1, 0]);
        }
        bytes.extend_from_slice(&[0x2c, 1]); // Truncated third descriptor.
        let adj = PictureAdjust { brightness: 0.2, ..Default::default() };
        let anim = decode_anim(&bytes, &adj).expect("complete prefix");
        assert_eq!(anim.ends, [0.1, 0.1 + 0.07]);
        assert_eq!(anim.frames[0].data_as_u8_slice(), [255, 51, 51, 255, 0, 0, 0, 0]);
        assert_eq!(anim.frames[1].data_as_u8_slice(), [255, 51, 51, 255, 51, 51, 255, 255]);
        bytes[6..10].copy_from_slice(&[1, 16, 0, 16]); // 4097 x 4096.
        assert!(decode_anim(&bytes, &adj).is_none());
    }

    #[test]
    fn gif_reduction_matches_the_reference_before_adjustment() {
        use image::{AnimationDecoder, Frame, Rgba, RgbaImage};
        let frames = [0, 1]
            .map(|n| Frame::new(RgbaImage::from_fn(2048, 4, |x, _| if (x + n) % 3 == 0 { Rgba([0, 0, 0, 0]) } else { Rgba([100, 50, 20, 255]) })));
        let mut bytes = Vec::new();
        image::codecs::gif::GifEncoder::new(&mut bytes).encode_frames(frames).expect("encode");
        let adj = PictureAdjust { alpha_inv: true, ..Default::default() };
        let anim = decode_anim(&bytes, &adj).expect("animation");
        let reference = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(&bytes)).expect("reference").into_frames();
        assert_eq!(anim.frames.len(), 2);
        for (actual, frame) in anim.frames.iter().zip(reference) {
            let mut expected = reduced(frame.expect("frame").buffer(), 1024, 2).expect("reduced");
            apply_adjust(&mut expected, &adj);
            assert_eq!(actual.data_as_u8_slice(), pixmap(&expected).expect("surface").data_as_u8_slice());
        }
    }

    #[test]
    fn a_gif_of_many_tiny_frames_keeps_only_the_frame_cap() {
        use image::{Delay, Frame, Rgba, RgbaImage};
        let frames = (0..GIF_MAX_FRAMES + 200).map(|i| {
            let c = if i % 2 == 0 { [255, 0, 0, 255] } else { [0, 0, 255, 255] };
            Frame::from_parts(RgbaImage::from_pixel(1, 1, Rgba(c)), 0, 0, Delay::from_numer_denom_ms(20, 1))
        });
        let mut out = Vec::new();
        image::codecs::gif::GifEncoder::new(&mut out).encode_frames(frames).expect("gif");
        let a = decode_anim(&out, &PictureAdjust::default()).expect("animated");
        assert_eq!(a.frames.len(), GIF_MAX_FRAMES);
        assert_eq!(a.ends.len(), GIF_MAX_FRAMES);
    }
}
