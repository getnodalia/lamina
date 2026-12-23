//! Thumbnails of the recent presentations on File › Home and Open, from the shared
//! `nodalia_theme::thumbs`: the first slide, drawn on a background thread, cached on disk by path,
//! size and time, and bounded. Files that are not presentations, and the web build, keep the icon.

use std::cell::RefCell;

use nodalia_theme::thumbs::{self, Thumbnail, Thumbs};

/// Presentations larger than this keep the icon: the whole file is read to draw its first slide.
#[cfg(not(target_arch = "wasm32"))]
const MAX_BYTES: u64 = 64 * 1024 * 1024;

thread_local! {
    static STORE: RefCell<Thumbs> = RefCell::new(Thumbs::new("lamina", std::sync::Arc::new(|path| render(path.to_str()?))));
}

/// Turn thumbnails on or off (Preferences). Off, the pictures in memory go, so this is asked once
/// for the whole list, never for one of its files.
pub(crate) fn set_enabled(on: bool) {
    STORE.with(|store| {
        let mut store = store.borrow_mut();
        if store.enabled() != on {
            store.set_enabled(on);
        }
    });
}

/// The thumbnail of `path` (its texture and size) once it is drawn; the first call starts it.
/// `None` while it is drawing, when the file has none or is gone, and with thumbnails off.
pub(crate) fn get(ctx: &egui::Context, path: &str) -> Option<(egui::TextureId, egui::Vec2)> {
    STORE.with(|store| store.borrow_mut().get(ctx, path))
}

/// How many pictures the list holds.
#[cfg(test)]
pub(crate) fn textures() -> usize {
    STORE.with(|store| store.borrow().textures())
}

/// Empty the disk cache (Preferences › General › Clear thumbnail cache).
pub(crate) fn clear() {
    STORE.with(|store| store.borrow_mut().clear());
}

/// The size of the disk cache, as text ("1.2 MB").
pub(crate) fn cache_size() -> String {
    thumbs::size_text(STORE.with(|store| store.borrow().cache_bytes()))
}

/// Read a presentation and draw its first slide.
#[cfg(not(target_arch = "wasm32"))]
fn render(path: &str) -> Option<Thumbnail> {
    if std::fs::metadata(path).ok()?.len() > MAX_BYTES {
        return None;
    }
    let doc = lamina_engine::cmd::file::read_presentation_file(path).ok()?.doc;
    let longer = doc.slide_size.width.max(doc.slide_size.height);
    if doc.slides.is_empty() || !longer.is_finite() || longer <= 0.0 {
        return None;
    }
    // Twice the size, then averaged down: small text turns into even grey lines.
    let opts = lamina_render::RenderOpts { scale: f64::from(thumbs::SIZE) * 2.0 / longer, threads: 0, ..Default::default() };
    let image = lamina_render::render_slide(&doc, 0, &opts);
    Thumbnail::fit(image.width, image.height, &image.pixels)
}

/// The browser has no files to read here.
#[cfg(target_arch = "wasm32")]
fn render(_path: &str) -> Option<Thumbnail> {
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
        assert!(render(junk.to_str().unwrap()).is_none());
        assert!(render(dir.join("missing.pptx").to_str().unwrap()).is_none());

        let deck = dir.join("deck.pptx");
        let mut session = lamina_engine::Session::with_new();
        lamina_engine::sample::open_sample(&mut session).unwrap();
        session.execute("file.saveAs", &serde_json::json!({ "path": deck })).unwrap();
        let thumb = render(deck.to_str().unwrap()).expect("a thumbnail");
        assert!(thumb.width <= thumbs::SIZE && thumb.height <= thumbs::SIZE);
        assert!(thumb.width > thumb.height, "a wide slide: {}x{}", thumb.width, thumb.height);
        assert!(thumb.rgba.chunks(4).any(|p| p != &thumb.rgba[..4]), "more than one flat colour");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
