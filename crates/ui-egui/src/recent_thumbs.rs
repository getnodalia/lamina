//! Thumbnails of the recent presentations on File › Home and Open, from the shared
//! `nodalia_theme::thumbs`: the first slide, drawn on a background thread, cached on disk by path,
//! size and time, and bounded. Files that are not presentations, and the web build, keep the icon.

use std::cell::RefCell;

use nodalia_theme::thumbs::{self, Thumbnail, Thumbs};

/// Presentations larger than this keep the icon: the whole file is read to draw its first slide.
#[cfg(not(target_arch = "wasm32"))]
const MAX_BYTES: u64 = 64 * 1024 * 1024;

thread_local! {
    static STORE: RefCell<Thumbs> = RefCell::new(Thumbs::new("lamina", std::sync::Arc::new(|path| render(path.to_str()?, thumbs::SIZE, 2.0))));
    static LARGE: RefCell<Thumbs> = RefCell::new(Thumbs::large("lamina", std::sync::Arc::new(|path| render(path.to_str()?, thumbs::LARGE, 1.0))));
}

/// Turn thumbnails on or off (Preferences). Off, the pictures in memory go, so this is asked once
/// for the whole list, never for one of its files.
pub(crate) fn set_enabled(on: bool) {
    for store in [&STORE, &LARGE] {
        store.with_borrow_mut(|store| {
            if store.enabled() != on {
                store.set_enabled(on);
            }
        });
    }
}

/// The thumbnail of `path` (its texture and size) once it is drawn; the first call starts it.
/// `None` while it is drawing, when the file has none or is gone, and with thumbnails off.
pub(crate) fn get(ctx: &egui::Context, path: &str) -> Option<(egui::TextureId, egui::Vec2)> {
    STORE.with(|store| store.borrow_mut().get(ctx, path))
}

/// The same slide, large and sharp: the last presentation on File › Home.
pub(crate) fn large(ctx: &egui::Context, path: &str) -> Option<(egui::TextureId, egui::Vec2)> {
    LARGE.with_borrow_mut(|store| store.get(ctx, path))
}

/// How many pictures the list holds.
#[cfg(test)]
pub(crate) fn textures() -> usize {
    STORE.with(|store| store.borrow().textures())
}

/// Empty the disk cache (Preferences › General › Clear thumbnail cache).
pub(crate) fn clear() {
    for store in [&STORE, &LARGE] {
        store.with_borrow_mut(Thumbs::clear);
    }
}

/// The size of the disk cache, as text ("1.2 MB").
pub(crate) fn cache_size() -> String {
    let bytes = [&STORE, &LARGE].map(|store| store.with_borrow(Thumbs::cache_bytes));
    thumbs::size_text(bytes.iter().fold(0, |sum, n| sum.saturating_add(*n)))
}

/// Read a presentation and draw its first slide, `side` pixels on its longer side, from a slide
/// drawn `over` times that size and averaged down: small text turns into even grey lines.
#[cfg(not(target_arch = "wasm32"))]
fn render(path: &str, side: u32, over: f64) -> Option<Thumbnail> {
    if std::fs::metadata(path).ok()?.len() > MAX_BYTES {
        return None;
    }
    let doc = lamina_engine::cmd::file::read_presentation_file(path).ok()?.doc;
    let longer = doc.slide_size.width.max(doc.slide_size.height);
    if doc.slides.is_empty() || !longer.is_finite() || longer <= 0.0 {
        return None;
    }
    let opts = lamina_render::RenderOpts { scale: f64::from(side) * over / longer, threads: 0, ..Default::default() };
    let image = lamina_render::render_slide(&doc, 0, &opts);
    Thumbnail::fit_to(side, image.width, image.height, &image.pixels)
}

/// The browser has no files to read here.
#[cfg(target_arch = "wasm32")]
fn render(_path: &str, _side: u32, _over: f64) -> Option<Thumbnail> {
    None
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn a_presentation_is_drawn_and_other_files_are_not() {
        let dir = std::env::temp_dir().join(format!("lamina-recent-thumbs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let junk = dir.join("junk.pptx");
        std::fs::write(&junk, b"not a presentation").unwrap();
        assert!(render(junk.to_str().unwrap(), thumbs::SIZE, 2.0).is_none());
        assert!(render(dir.join("missing.pptx").to_str().unwrap(), thumbs::SIZE, 2.0).is_none());

        let deck = dir.join("deck.pptx");
        let mut session = lamina_engine::Session::with_new();
        lamina_engine::sample::open_sample(&mut session).unwrap();
        session.execute("file.saveAs", &serde_json::json!({ "path": deck })).unwrap();
        let thumb = render(deck.to_str().unwrap(), thumbs::SIZE, 2.0).expect("a thumbnail");
        assert!(thumb.width <= thumbs::SIZE && thumb.height <= thumbs::SIZE);
        assert!(thumb.width > thumb.height, "a wide slide: {}x{}", thumb.width, thumb.height);
        assert!(thumb.rgba.chunks(4).any(|p| p != &thumb.rgba[..4]), "more than one flat colour");
        let large = render(deck.to_str().unwrap(), thumbs::LARGE, 1.0).expect("a large picture");
        assert_eq!(large.width, thumbs::LARGE);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
