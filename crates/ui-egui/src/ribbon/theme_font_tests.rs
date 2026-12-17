//! The Font box names a theme font the way PowerPoint does ("Calibri (Body)"), and the proofing
//! language the status bar shows follows the deck when nothing is selected.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::json;

use crate::{Services, SlideApp};
use lamina_engine::Session;

fn app() -> SlideApp {
    SlideApp::new(Session::with_new(), Services::default())
}

#[test]
fn theme_fonts_are_listed_with_their_role_and_keep_the_reference() {
    let mut app = app();
    let state = app.session.execute("format.state", &json!({})).unwrap();
    let entries = crate::ribbon::home::theme_font_entries(&app, &state);
    assert_eq!(entries.len(), 2);
    assert!(entries[0].0.ends_with("(Headings)") && entries[0].1 == "+mj-lt", "{entries:?}");
    assert!(entries[1].0.ends_with("(Body)") && entries[1].1 == "+mn-lt", "{entries:?}");
    // Choosing an entry stores the theme reference, not the family it resolves to.
    app.session.execute("insert.textBox", &json!({"text": "Hello"})).unwrap();
    app.session.execute("format.font", &json!({"family": "+mn-lt"})).unwrap();
    let st = app.session.execute("format.state", &json!({})).unwrap();
    assert_eq!(st["fontRef"], "+mn-lt", "{st}");
    app.session.execute("format.font", &json!({"family": "+mj-lt"})).unwrap();
    assert_eq!(app.session.execute("format.state", &json!({})).unwrap()["fontRef"], "+mj-lt");
}

#[test]
fn the_status_bar_language_follows_the_deck_with_nothing_selected() {
    let mut app = app();
    app.session.execute("insert.textBox", &json!({"text": "Hola"})).unwrap();
    app.session.execute("format.languageAll", &json!({"lang": "es-ES"})).unwrap();
    app.session.execute("edit.deselect", &json!({})).ok();
    assert_eq!(crate::dialogs::selected_language(&app).0, "es-ES");
}

#[test]
fn the_presenter_view_speaks_spanish() {
    use crate::i18n::Language;
    for label in [
        "Presenter View",
        "End Show",
        "Next ▶",
        "Previous",
        "Resume",
        "Pause",
        "Reset",
        "Black",
        "Black on",
        "White",
        "White on",
        "All slides",
        "All slides on",
        "Zoom",
        "Zoom…",
        "Zoom on",
        "Next",
        "End of slide show",
        "Notes",
        "No notes.",
    ] {
        assert_ne!(Language::Es.tr(label), label, "{label} has no Spanish");
    }
}

#[test]
fn an_empty_deck_reports_its_own_default_language() {
    let mut app = app();
    app.session.execute("format.languageAll", &json!({"lang": "fr-FR"})).unwrap();
    let st = app.session.active().unwrap();
    assert_eq!(lamina_engine::spell::deck_default_language(&st.doc).as_deref(), Some("fr-FR"));
}
