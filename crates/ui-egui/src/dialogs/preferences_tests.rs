//! The Preferences (Options) dialog: controls apply as they change and Cancel, Esc and the
//! window's close button put the settings back the way they were (#752, reported as #878).

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use lamina_engine::Session;
use serde_json::json;

use crate::theme::Brightness;
use crate::{Services, SlideApp};

/// Go to one of the Preferences sections (they are the tabs of the column beside the controls).
pub(crate) fn pane(h: &mut Harness<'_, SlideApp>, label: &str) {
    h.get_by_role_and_label(egui::accesskit::Role::Tab, label).click();
    h.run_steps(2);
}

fn harness() -> Harness<'static, SlideApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_ui_state(
        |ui, app: &mut SlideApp| {
            app.logic(ui.ctx());
            app.ui(ui);
        },
        SlideApp::new(Session::with_new(), Services::default()),
    );
    // The app keeps asking for frames, so step instead of run().
    h.run_steps(3);
    h
}

fn open_options(h: &mut Harness<'_, SlideApp>) {
    h.state_mut().run("app.dialog", json!({"id": "preferences"})).expect("open Options");
    h.run_steps(3);
}

fn dark(app: &SlideApp) -> bool {
    app.ui.brightness == Brightness::Dark
}

/// A checkbox applies as it is toggled and Cancel puts the old value back.
#[test]
fn options_cancel_undoes_the_changes() {
    let mut h = harness();
    let was = h.state().session.prefs.smart_guides;
    open_options(&mut h);
    pane(&mut h, "Editing");

    h.query_by_label("Show smart guides").expect("the checkbox is there").click();
    h.run_steps(2);
    assert_eq!(h.state().session.prefs.smart_guides, !was, "the change applies as it is made");

    h.query_by_label("Cancel").expect("the Cancel button is there").click();
    h.run_steps(2);
    assert_eq!(h.state().session.prefs.smart_guides, was, "Cancel restores the setting");
    assert!(h.state().dialog.is_none(), "and the dialog closes");
}

/// Every Editing setting and the name field go back on Cancel, not only the first checkbox: a
/// reporter who changed a different control and saw Cancel do nothing has the same answer.
#[test]
fn options_cancel_undoes_every_editing_setting() {
    let mut h = harness();
    let before = h.state().session.prefs.clone();
    open_options(&mut h);

    // The name field (General): it writes into the settings as it is typed.
    let name = h.get_all_by_role(egui::accesskit::Role::TextInput).last().expect("the name field is there");
    name.click();
    h.run_steps(1);
    h.event(egui::Event::Text("Z".into()));
    h.run_steps(1);
    for (section, label) in
        [("Editing", "Snap objects to grid"), ("Proofing", "Replace straight quotes with smart quotes"), ("Proofing", "AutoCorrect as you type")]
    {
        pane(&mut h, section);
        h.query_by_label(label).unwrap_or_else(|| panic!("the {label} checkbox is there")).click();
        h.run_steps(1);
    }
    let changed = h.state().session.prefs.clone();
    assert_ne!(
        (changed.snap_to_grid, changed.smart_quotes, changed.autocorrect),
        (before.snap_to_grid, before.smart_quotes, before.autocorrect),
        "the settings apply as they are changed"
    );
    assert_ne!(changed.author, before.author, "the name applies as it is typed: {:?}", changed.author);

    h.query_by_label("Cancel").expect("the Cancel button is there").click();
    h.run_steps(2);
    let after = h.state().session.prefs.clone();
    assert_eq!(after.snap_to_grid, before.snap_to_grid, "snap to grid is restored");
    assert_eq!(after.smart_quotes, before.smart_quotes, "smart quotes are restored");
    assert_eq!(after.autocorrect, before.autocorrect, "autocorrect is restored");
    assert_eq!(after.author, before.author, "the name is restored");
}

/// The appearance toggle and the interface size go back on Cancel, too; Esc acts as Cancel.
#[test]
fn options_cancel_puts_the_appearance_and_scale_back() {
    let mut h = harness();
    let (dark_before, scale_before) = (dark(h.state()), h.state().ui.ui_scale);
    open_options(&mut h);

    h.get_by_role_and_label(egui::accesskit::Role::RadioButton, if dark(h.state()) { "Light" } else { "Dark" }).click();
    h.run_steps(2);
    assert!(dark(h.state()), "the appearance applies as it is toggled");

    // Choosing another size in the dropdown applies it at once.
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Interface size").click();
    h.run_steps(2);
    h.get_by_label(if scale_before > 1.4 { "75%" } else { "150%" }).click();
    h.run_steps(2);
    let scale_in_dialog = h.state().ui.ui_scale;
    assert!((scale_in_dialog - scale_before).abs() > 1e-3, "the slider applied a new size");

    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(dark(h.state()), dark_before, "Esc restores the appearance");
    assert!((h.state().ui.ui_scale - scale_before).abs() < 1e-3, "Esc restores the size");
    assert!(h.state().dialog.is_none(), "and the dialog closes");
}

/// The window's close button is the same as Cancel: the settings go back.
#[test]
fn options_close_button_restores_the_settings() {
    let mut h = harness();
    let was = h.state().session.prefs.smart_guides;
    open_options(&mut h);
    pane(&mut h, "Editing");

    h.query_by_label("Show smart guides").expect("the checkbox is there").click();
    h.run_steps(2);
    assert_eq!(h.state().session.prefs.smart_guides, !was, "the change applies as it is made");

    h.get_all_by_label("Close window").next().expect("the window's close button is there").click();
    h.run_steps(2);
    assert_eq!(h.state().session.prefs.smart_guides, was, "the close button restores the setting");
    assert!(h.state().dialog.is_none(), "and the dialog closes");
}

/// The theme row offers System, Light and Dark, and a first run follows the desktop.
#[test]
fn the_theme_row_offers_following_the_system() {
    let mut h = harness();
    assert!(h.state().ui.system_theme, "a first run follows the desktop");
    open_options(&mut h);
    for label in ["System", "Light", "Dark"] {
        assert!(h.query_all_by_role_and_label(egui::accesskit::Role::RadioButton, label).next().is_some(), "no {label} radio");
    }
    h.get_by_role_and_label(egui::accesskit::Role::RadioButton, "Dark").click();
    h.run_steps(2);
    assert!(dark(h.state()) && !h.state().ui.system_theme, "an explicit choice stops following the desktop");
    h.get_by_role_and_label(egui::accesskit::Role::RadioButton, "System").click();
    h.run_steps(2);
    assert!(h.state().ui.system_theme, "System follows the desktop again");
}

/// `view.theme` takes the three modes and refuses anything else.
#[test]
fn view_theme_takes_system_light_and_dark() {
    let mut h = harness();
    let app = h.state_mut();
    app.run("view.theme", json!({"mode": "dark"})).unwrap();
    assert!(dark(app) && !app.ui.system_theme);
    app.run("view.theme", json!({"mode": "light"})).unwrap();
    assert!(!dark(app) && !app.ui.system_theme);
    app.run("view.theme", json!({"mode": "system"})).unwrap();
    assert!(app.ui.system_theme);
    assert!(app.run("view.theme", json!({"mode": "sepia"})).is_err());
    assert!(app.run("view.theme", json!({})).is_err());
}

/// Settings saved before "System" existed keep the explicit choice they had.
#[test]
fn an_older_settings_file_keeps_its_explicit_theme() {
    let mut state = serde_json::to_value(crate::UiState::default()).unwrap();
    state.as_object_mut().unwrap().remove("systemTheme");
    let old: crate::UiState = serde_json::from_value(state).unwrap();
    assert!(!old.system_theme);
}

/// The View and Slide Show switches, the shape of new slides and the recent list change what the
/// app does, and Cancel puts every one back.
#[test]
fn the_view_show_and_recent_settings_work_and_cancel_restores_them() {
    let mut h = harness();
    h.state_mut().ui.recent = vec!["/tmp/a.pptx".into()];
    let before = h.state().ui.clone();
    open_options(&mut h);
    for (section, labels) in [
        ("View", &["Show the rulers", "Show the notes below the slide", "Turn slides with the mouse wheel when the slide fits"][..]),
        ("Slide Show", &["Use Presenter View with a second screen", "Keep mouse cursor visible", "End with a black slide"][..]),
        ("Save", &["Clear the recent list"][..]),
    ] {
        pane(&mut h, section);
        for label in labels {
            h.query_by_label(label).unwrap_or_else(|| panic!("{label} is there")).click();
            h.run_steps(1);
        }
    }
    h.state_mut().ui.recent_limit = 5;
    h.state_mut().session.prefs.new_standard = true;
    let ui = h.state().ui.clone();
    assert_eq!((ui.ruler, ui.notes, ui.wheel_turns_slides), (!before.ruler, !before.notes, false));
    assert_eq!((ui.presenter_view, ui.show_keep_cursor, ui.show_end_screen), (false, true, false));
    assert!(ui.recent.is_empty());

    h.query_by_label("Cancel").expect("the Cancel button is there").click();
    h.run_steps(2);
    let ui = &h.state().ui;
    assert_eq!((ui.ruler, ui.notes, ui.wheel_turns_slides), (before.ruler, before.notes, true));
    assert_eq!((ui.presenter_view, ui.show_keep_cursor, ui.show_end_screen), (true, false, true));
    assert_eq!((ui.recent_limit, ui.recent.len()), (before.recent_limit, 1));
    assert!(!h.state().session.prefs.new_standard);
}

/// New presentations take the shape chosen in Preferences unless the command names a size.
#[test]
fn new_presentations_take_the_shape_in_preferences() {
    let mut app = SlideApp::new(Session::with_new(), Services::default());
    app.session.prefs.new_standard = true;
    app.run("file.new", json!({})).unwrap();
    assert_eq!(app.session.active().unwrap().doc.slide_size, lamina_model::defaults::STANDARD);
    app.run("file.new", json!({"size": [960, 540]})).unwrap();
    assert_eq!(app.session.active().unwrap().doc.slide_size, lamina_model::defaults::WIDE);
}

/// Without the end screen, going past the last slide closes the show.
#[test]
fn a_show_without_the_end_screen_closes_after_the_last_slide() {
    for (end_screen, open) in [(true, true), (false, false)] {
        let mut h = harness();
        h.state_mut().ui.show_end_screen = end_screen;
        h.state_mut().start_show(0, false);
        h.run_steps(2);
        for _ in 0..h.state().session.active().unwrap().doc.slides.len() {
            h.key_press(egui::Key::ArrowRight);
            h.run_steps(2);
        }
        assert_eq!(h.state().show.is_some(), open, "end screen {end_screen}");
    }
}
