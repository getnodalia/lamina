// SPDX-License-Identifier: MIT OR Apache-2.0
//! Read a separate presentation, keeping the local save destination of the original untouched.
use crate::SlideApp;
use egui::Ui;
use serde_json::json;

fn read_copy(app: &mut SlideApp, name: &str, data: &[u8]) -> Result<(), String> {
    let params = json!({"name": name, "data": lamina_engine::cmd::base64_encode(data)});
    app.run("file.openBytes", params).map(|_| ())
}

fn write_copy(app: &SlideApp) -> Result<Vec<u8>, String> {
    let doc = app.session.active().ok_or_else(|| crate::i18n::t("Open").to_string())?;
    lamina_engine::cmd::file::save_bytes(&doc.doc, "pptx").map_err(|e| e.to_string())
}

pub(super) fn open(app: &mut SlideApp, ui: &mut Ui) -> bool {
    let lang = app.ui.language.unwrap_or_else(crate::i18n::Language::system).code();
    nodalia_cloud_ui::copies::open_copy(ui, "lamina", lang, "pptx", |name, data| read_copy(app, name, data))
}

pub(super) fn save(app: &SlideApp, ui: &mut Ui) {
    let lang = app.ui.language.unwrap_or_else(crate::i18n::Language::system).code();
    nodalia_cloud_ui::copies::save_copy(ui, "lamina", lang, "pptx", |_| write_copy(app));
}

#[test]
fn a_cloud_presentation_opens_without_a_local_save_target() -> Result<(), String> {
    let mut app = SlideApp::new(lamina_engine::Session::with_new(), crate::Services::default());
    let original = app.session.active().map(|d| d.uid);
    let data = write_copy(&app)?;
    assert_eq!(original, app.session.active().map(|d| d.uid));
    read_copy(&mut app, "Slides.pptx", &data)?;
    assert_ne!(original, app.session.active().map(|d| d.uid));
    assert!(app.session.active().is_some_and(|d| d.path.is_none()));
    Ok(())
}
