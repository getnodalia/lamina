use nodalia_theme::office;
use nodalia_theme::office_prefs::{self, Pane};

use super::{Dialog, SlideApp, Value, json, theme};

/// What the Preferences dialog can change, as it was when the dialog opened.
pub(super) fn preferences_snapshot(app: &SlideApp) -> Value {
    json!({
        "language": app.ui.language,
        "dark": app.ui.brightness == theme::Brightness::Dark,
        "systemTheme": app.ui.system_theme,
        "uiScale": app.ui.ui_scale,
        "windowControls": serde_json::to_value(app.ui.window_controls).unwrap_or(Value::Null),
        "startScreen": app.ui.start_screen,
        "view": VIEW_SWITCHES.map(|(_, _, field)| *field(&mut app.ui.clone())),
        "recentLimit": app.ui.recent_limit,
        "recent": app.ui.recent,
        "prefs": serde_json::to_value(&app.session.prefs).unwrap_or(Value::Null),
    })
}

/// Puts back the settings the Preferences dialog opened with (Cancel, Esc, the close button).
pub(super) fn restore_preferences(app: &mut SlideApp, d: &Dialog) {
    let Some(before) = d.params.get("before") else { return };
    if let Some(language) = before.get("language") {
        app.ui.language = serde_json::from_value(language.clone()).unwrap_or(None);
    }
    if let Some(dark) = before.get("dark").and_then(Value::as_bool) {
        let system = before.get("systemTheme").and_then(Value::as_bool).unwrap_or(false);
        let mode = if system {
            "system"
        } else if dark {
            "dark"
        } else {
            "light"
        };
        let _ = app.run("view.theme", json!({ "mode": mode }));
    }
    if let Some(scale) = before.get("uiScale").and_then(Value::as_f64) {
        app.ui.ui_scale = scale as f32;
    }
    if let Some(wc) = before.get("windowControls").and_then(|w| serde_json::from_value(w.clone()).ok()) {
        app.ui.window_controls = wc;
    }
    if let Some(on) = before.get("startScreen").and_then(Value::as_bool) {
        app.ui.start_screen = on;
    }
    if let Some(values) = before.get("view").and_then(Value::as_array) {
        for ((_, _, field), value) in VIEW_SWITCHES.iter().zip(values) {
            if let Some(on) = value.as_bool() {
                *field(&mut app.ui) = on;
            }
        }
    }
    if let Some(limit) = before.get("recentLimit").and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok()) {
        app.ui.recent_limit = limit;
    }
    if let Some(recent) = before.get("recent").and_then(|r| serde_json::from_value(r.clone()).ok()) {
        app.ui.recent = recent;
    }
    if let Some(prefs) = before.get("prefs").and_then(|p| serde_json::from_value(p.clone()).ok()) {
        app.session.prefs = prefs;
    }
}

/// A yes-or-no setting of the window: the pane it is in, its label, and where it is kept.
type Switch = (&'static str, &'static str, fn(&mut crate::UiState) -> &mut bool);

/// What the editor shows around the slide, and how a slide show behaves.
const VIEW_SWITCHES: [Switch; 8] = [
    ("view", "Show the rulers", |ui| &mut ui.ruler),
    ("view", "Show the gridlines", |ui| &mut ui.gridlines),
    ("view", "Show the guides", |ui| &mut ui.guides),
    ("view", "Show the notes below the slide", |ui| &mut ui.notes),
    ("view", "Turn slides with the mouse wheel when the slide fits", |ui| &mut ui.wheel_turns_slides),
    ("show", "Use Presenter View with a second screen", |ui| &mut ui.presenter_view),
    ("show", "Keep mouse cursor visible", |ui| &mut ui.show_keep_cursor),
    ("show", "End with a black slide", |ui| &mut ui.show_end_screen),
];

fn switches(app: &mut SlideApp, ui: &mut egui::Ui, pane: &str, lang: crate::i18n::Language, look: &office::Look) {
    for (_, label, field) in VIEW_SWITCHES.iter().filter(|(id, ..)| *id == pane) {
        office_prefs::toggle(ui, look, lang.tr(label), None, field(&mut app.ui));
    }
}

/// The Preferences panes, as (id, label, icon). The first is shown when Preferences opens.
pub(crate) const PREFERENCE_PANES: [(&str, &str, &str); 8] = [
    ("general", "General", "settings"),
    ("view", "View", "view"),
    ("editing", "Editing", "pencil"),
    ("proofing", "Proofing", "spellcheck"),
    ("show", "Slide Show", "present"),
    ("save", "Save", "save"),
    ("assistant", "AI assistant", "sparkle"),
    ("advanced", "Advanced", "workspace"),
];

/// Shared controls for the Preferences page and the legacy dialog: the panes of every Nodalia
/// office app, each setting applying as it changes. Returns false when a control replaced the
/// dialog (AutoCorrect Options…), so the caller opens that one instead.
pub(crate) fn preference_controls(app: &mut SlideApp, ui: &mut egui::Ui, d: &mut Dialog) -> bool {
    let lang = app.ui.language.unwrap_or_else(crate::i18n::Language::system);
    let look = crate::backstage::office_look(app.ui.brightness == theme::Brightness::Dark);
    let pane = d.get("pane", PREFERENCE_PANES[0].0);
    let pane = PREFERENCE_PANES.iter().map(|(id, ..)| *id).find(|id| *id == pane).unwrap_or(PREFERENCE_PANES[0].0);
    let panes: Vec<Pane> = PREFERENCE_PANES.iter().map(|(id, label, icon)| Pane::new(id, lang.tr(label), icon)).collect();
    let mut keep = true;
    let picked = office_prefs::preferences(ui, &look, &panes, pane, |ui| match pane {
        "view" | "show" => switches(app, ui, pane, lang, &look),
        "editing" => editing_pane(app, ui, lang, &look),
        "proofing" => keep = proofing_pane(app, ui, d, lang, &look),
        "save" => save_pane(app, ui, lang, &look),
        "assistant" => assistant_pane(app, ui),
        "advanced" => advanced_pane(app, ui, lang, &look),
        _ => general_pane(app, ui, d, lang, &look),
    });
    if let Some(id) = picked {
        d.fields.insert("pane".into(), id);
    }
    keep
}

/// The display theme, window controls, interface language and size, the Start screen, and the
/// name comments are made under.
fn general_pane(app: &mut SlideApp, ui: &mut egui::Ui, d: &mut Dialog, lang: crate::i18n::Language, look: &office::Look) {
    office::settings(ui, "preferences_general", |ui| {
        let mode = if app.ui.system_theme {
            "system"
        } else if app.ui.brightness == theme::Brightness::Dark {
            "dark"
        } else {
            "light"
        };
        let labels = [lang.tr("System"), lang.tr("Light"), lang.tr("Dark")];
        if let Some(value) = office_prefs::theme_row(ui, look, lang.tr("Display theme"), mode, labels) {
            let _ = app.run("view.theme", json!({"mode": value}));
        }
        // The web build installs no icon to choose.
        if nodalia_app_icon::installed(ui.ctx()) {
            ui.label(
                egui::RichText::new(nodalia_app_icon::texts(lang.code()).title)
                    .font(egui::FontId::new(13.5, look.regular.clone()))
                    .color(nodalia_theme::for_egui::color(look.palette.text_primary)),
            );
            nodalia_app_icon::preferences(ui, lang.code());
            ui.end_row();
        }
        if app.client_frame && !nodalia_caption::WANTED {
            let options = [("nodalia", lang.tr("Nodalia")), ("system", lang.tr("Use the desktop's"))];
            let current = if app.ui.window_controls == crate::WindowControls::Nodalia { "nodalia" } else { "system" };
            if let Some(value) = office_prefs::dropdown_row(ui, look, lang.tr("Window controls"), "window_controls", current, &options) {
                app.ui.window_controls = if value == "nodalia" { crate::WindowControls::Nodalia } else { crate::WindowControls::System };
            }
        }
        // Each language under its own name, whatever language the interface is in.
        let languages = crate::i18n::Language::for_picker();
        let mut options = vec![("auto", lang.tr("Automatic"))];
        options.extend(languages.iter().map(|l| (l.code(), l.name())));
        let current = app.ui.language.map_or("auto", crate::i18n::Language::code);
        if let Some(value) = office_prefs::dropdown_row(ui, look, lang.tr("Interface language"), "language", current, &options) {
            app.ui.language = languages.iter().copied().find(|l| l.code() == value);
        }
        let sizes = [("75", "75%"), ("90", "90%"), ("100", lang.tr("Automatic")), ("110", "110%"), ("125", "125%"), ("150", "150%"), ("175", "175%")];
        let current = format!("{}", (app.ui.ui_scale * 100.0).round() as i32);
        let near = sizes
            .iter()
            .map(|(v, _)| *v)
            .min_by_key(|v| v.parse::<i32>().map_or(i32::MAX, |n| (n - current.parse::<i32>().unwrap_or(100)).abs()))
            .unwrap_or("100");
        if let Some(value) = office_prefs::dropdown_row(ui, look, lang.tr("Interface size"), "interface_size", near, &sizes) {
            app.ui.ui_scale = value.parse::<f32>().unwrap_or(100.0) / 100.0;
        }
        let shapes = [("wide", lang.tr("Widescreen (16:9)")), ("standard", lang.tr("Standard (4:3)"))];
        let current = if app.session.prefs.new_standard { "standard" } else { "wide" };
        if let Some(value) = office_prefs::dropdown_row(ui, look, lang.tr("Slides of new presentations"), "new_slides", current, &shapes) {
            app.session.prefs.new_standard = value == "standard";
        }
        if d.id == "preferences" {
            let mut author = app.session.prefs.author.clone();
            if office_prefs::text_row(ui, look, lang.tr("Your name (comments)"), &mut author) {
                app.session.prefs.author = author;
            }
        }
    });
    ui.add_space(10.0);
    office_prefs::toggle(ui, look, lang.tr("Show the Start screen when Lámina starts"), None, &mut app.ui.start_screen);
    office_prefs::toggle(ui, look, lang.tr("Show thumbnails of recent files"), None, &mut app.ui.recent_thumbnails);
    // The browser build has no files, so no cache either.
    if !cfg!(target_arch = "wasm32") {
        ui.horizontal(|ui| {
            if ui.button(lang.tr("Clear thumbnail cache")).clicked() {
                crate::recent_thumbs::clear();
            }
            ui.label(egui::RichText::new(crate::recent_thumbs::cache_size()).weak());
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    nodalia_cloud_ui::preferences(ui, "lamina", lang.code());
}

/// The unit the rulers and size fields show, snapping and guides, the grid, and the undo depth.
fn editing_pane(app: &mut SlideApp, ui: &mut egui::Ui, lang: crate::i18n::Language, look: &office::Look) {
    use lamina_geom::Unit;
    office::settings(ui, "preferences_editing", |ui| {
        let units = [("in", lang.tr("Inches")), ("cm", lang.tr("Centimeters")), ("pt", lang.tr("Points")), ("px", lang.tr("Pixels"))];
        let code = |u: Unit| match u {
            Unit::Inches => "in",
            Unit::Centimeters => "cm",
            Unit::Points => "pt",
            Unit::Pixels => "px",
        };
        if let Some(value) = office_prefs::dropdown_row(ui, look, lang.tr("Measurement units"), "units", code(app.session.prefs.units), &units) {
            app.session.prefs.units = match value.as_str() {
                "cm" => Unit::Centimeters,
                "pt" => Unit::Points,
                "px" => Unit::Pixels,
                _ => Unit::Inches,
            };
        }
        let unit = app.session.prefs.units;
        let per = unit.points_per_unit();
        let suffix = format!(" {}", super::slide_size::unit_abbr(unit));
        let mut spacing = app.session.prefs.grid_spacing / per;
        if office_prefs::number_row(ui, look, lang.tr("Grid spacing"), &mut spacing, 0.01..=1000.0 / per, 0.01, &suffix) {
            app.session.prefs.grid_spacing = (spacing * per).clamp(0.5, 1000.0);
        }
        let mut offset = app.session.prefs.duplicate_offset / per;
        if office_prefs::number_row(ui, look, lang.tr("Offset of duplicates and pasted objects"), &mut offset, 0.0..=1000.0 / per, 0.01, &suffix) {
            app.session.prefs.duplicate_offset = (offset * per).clamp(0.0, 1000.0);
        }
        let mut undo = app.session.prefs.undo_limit as f64;
        if office_prefs::number_row(ui, look, lang.tr("Undo levels"), &mut undo, 1.0..=lamina_engine::MAX_UNDO_LIMIT as f64, 1.0, "") {
            app.session.prefs.undo_limit = undo as usize;
        }
    });
    ui.add_space(10.0);
    office_prefs::toggle(ui, look, lang.tr("Show smart guides"), None, &mut app.session.prefs.smart_guides);
    office_prefs::toggle(ui, look, lang.tr("Snap objects to grid"), None, &mut app.session.prefs.snap_to_grid);
}

/// AutoCorrect and smart quotes. False when AutoCorrect Options… replaced the dialog.
fn proofing_pane(app: &mut SlideApp, ui: &mut egui::Ui, d: &mut Dialog, lang: crate::i18n::Language, look: &office::Look) -> bool {
    office_prefs::toggle(ui, look, lang.tr("Replace straight quotes with smart quotes"), None, &mut app.session.prefs.smart_quotes);
    office_prefs::toggle(ui, look, lang.tr("AutoCorrect as you type"), None, &mut app.session.prefs.autocorrect);
    ui.add_space(4.0);
    if ui.button(lang.tr("AutoCorrect Options…")).clicked() {
        *d = Dialog::new("autocorrect");
        return false;
    }
    true
}

/// How often unsaved presentations are kept for recovery.
fn save_pane(app: &mut SlideApp, ui: &mut egui::Ui, lang: crate::i18n::Language, look: &office::Look) {
    office::settings(ui, "preferences_save", |ui| {
        let mut minutes = app.session.prefs.recovery_minutes;
        if office_prefs::number_row(
            ui,
            look,
            lang.tr("Save AutoRecover information every"),
            &mut minutes,
            0.2..=120.0,
            0.1,
            &format!(" {}", lang.tr("min")),
        ) {
            app.session.prefs.recovery_minutes = minutes;
        }
    });
    office::hint(ui, look, lang.tr("Unsaved presentations are kept so they can be recovered after a crash."));
    ui.add_space(10.0);
    office::settings(ui, "preferences_recent", |ui| {
        let sizes = ["5", "12", "20", "30", "50"].map(|n| (n, n));
        let current = app.ui.recent_limit.to_string();
        if let Some(n) = office_prefs::dropdown_row(ui, look, lang.tr("Recent presentations to remember"), "recent_limit", &current, &sizes) {
            app.ui.recent_limit = n.parse().unwrap_or(crate::RECENT_MAX);
        }
    });
    if ui.add_enabled(!app.ui.recent.is_empty(), egui::Button::new(lang.tr("Clear the recent list"))).clicked() {
        app.ui.recent.clear();
    }
}

fn assistant_pane(app: &mut SlideApp, ui: &mut egui::Ui) {
    #[cfg(not(target_arch = "wasm32"))]
    crate::assistant::preferences(app, ui);
    #[cfg(target_arch = "wasm32")]
    let _ = (app, ui);
}

/// Where Lámina keeps its files and what it runs on.
fn advanced_pane(app: &mut SlideApp, ui: &mut egui::Ui, lang: crate::i18n::Language, look: &office::Look) {
    let _ = app;
    office::section(ui, look, lang.tr("About this copy"), |ui| {
        office::hint(ui, look, &format!("Lámina {} · {} ({})", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH));
    });
}
