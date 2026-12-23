//! Every screen draws its text in the interface language. Each surface (a ribbon tab, a task
//! pane, a File page, a dialog) is drawn in English and in Spanish; a label that reads the same
//! in both while the Spanish table has a row for it was drawn without going through `t()`.

use std::collections::{BTreeMap, BTreeSet};

use egui_kittest::Harness;
use egui_kittest::kittest::NodeT as _;
use lamina_engine::Session;
use serde_json::json;

use crate::backstage::Page;
use crate::dialogs::Dialog;
use crate::i18n::Language;
use crate::state::ViewMode;
use crate::{Services, SlideApp};

/// Everything the accessibility tree names on the current frame.
fn shown(h: &Harness<'_, SlideApp>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for node in h.root().children_recursive() {
        let n = node.accesskit_node();
        for text in [n.label(), n.value()].into_iter().flatten() {
            let text = text.trim();
            if !text.is_empty() {
                out.insert(text.to_owned());
            }
        }
    }
    out
}

/// Puts the app into the state of one surface.
type Setup = Box<dyn Fn(&mut SlideApp)>;

fn surface(language: Language, setup: &dyn Fn(&mut SlideApp)) -> BTreeSet<String> {
    let mut s = Session::with_new();
    s.execute("slide.new", &json!({"layout": "titleAndContent", "title": "Title"})).unwrap();
    let mut app = SlideApp::new(s, Services::default());
    app.ui.language = Some(language);
    setup(&mut app);
    // Only the text is read here; an unnamed field is the accessibility tests' business.
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).with_accessibility_check(false).build_ui_state(
        |ui, app: &mut SlideApp| {
            app.logic(ui.ctx());
            app.ui(ui);
        },
        app,
    );
    h.run_steps(4);
    shown(&h)
}

/// Labels that read the same in English and Spanish on this surface.
fn same_in_both(setup: &dyn Fn(&mut SlideApp)) -> Vec<String> {
    let en = surface(Language::En, setup);
    let es = surface(Language::Es, setup);
    en.intersection(&es).cloned().collect()
}

fn surfaces() -> Vec<(String, Setup)> {
    let mut v: Vec<(String, Setup)> = Vec::new();
    for tab in crate::ribbon::TABS {
        v.push((format!("tab {tab}"), Box::new(move |app: &mut SlideApp| app.ui.tab = tab.to_string())));
    }
    for (name, view) in
        [("outline", ViewMode::Outline), ("sorter", ViewMode::Sorter), ("notesPage", ViewMode::NotesPage), ("reading", ViewMode::Reading)]
    {
        v.push((format!("view {name}"), Box::new(move |app: &mut SlideApp| app.ui.view = view)));
    }
    for pane in ["format", "animation", "selection", "comments", "designer", "background", "smartart"] {
        v.push((format!("pane {pane}"), Box::new(move |app: &mut SlideApp| app.ui.pane = Some(pane.to_string()))));
    }
    // What a selection adds: the contextual tabs and the panes that read the selected shape.
    let insert_shape = |app: &mut SlideApp| {
        app.session.execute("shape.insert", &json!({"preset": "rect", "rect": [100.0, 100.0, 300.0, 120.0], "text": "Hello"})).unwrap();
    };
    let tab = "Shape Format";
    v.push((
        format!("shape selected, tab {tab}"),
        Box::new(move |app: &mut SlideApp| {
            insert_shape(app);
            app.ui.tab = tab.to_string();
        }),
    ));
    for pane in ["format", "animation"] {
        for format_tab in ["fill", "effects", "size", "text"] {
            v.push((
                format!("shape selected, pane {pane} {format_tab}"),
                Box::new(move |app: &mut SlideApp| {
                    insert_shape(app);
                    app.ui.pane = Some(pane.to_string());
                    app.ui.format_tab = format_tab.to_string();
                }),
            ));
        }
    }
    for tab in ["Table Design", "Layout"] {
        v.push((
            format!("table selected, tab {tab}"),
            Box::new(move |app: &mut SlideApp| {
                app.session.execute("insert.table", &json!({"rows": 2, "cols": 2})).unwrap();
                app.ui.tab = tab.to_string();
            }),
        ));
    }
    for page in Page::ALL {
        v.push((format!("file {page:?}"), Box::new(move |app: &mut SlideApp| app.open_backstage(page))));
    }
    for name in [
        "about",
        "action",
        "altText",
        "autocorrect",
        "bullets",
        "chartData",
        "close",
        "comment",
        "customShow",
        "dateTime",
        "equation",
        "export",
        "find",
        "gridOptions",
        "hyperlink",
        "language",
        "outline",
        "paragraph",
        "pasteSpecial",
        "preferences",
        "quit",
        "renameSection",
        "replaceFonts",
        "reuseSlides",
        "shortcuts",
        "slideSize",
        "smartart",
        "spelling",
        "table",
        "tabs",
        "themeColors",
        "themeFonts",
        "trim",
        "zoom",
    ] {
        v.push((format!("dialog {name}"), Box::new(move |app: &mut SlideApp| app.dialog = Some(Dialog::new(name)))));
    }
    v
}

/// Labels drawn in English in a Spanish interface although the Spanish table translates them.
fn untranslated(setup: &dyn Fn(&mut SlideApp)) -> Vec<String> {
    same_in_both(setup).into_iter().filter(|label| Language::Es.tr(label) != label.as_str()).collect()
}

/// A screen that draws a label the table translates, without going through `t()`, shows English
/// to everyone who runs Lámina in Spanish.
#[test]
fn spanish_interface_has_no_untranslated_label() {
    let mut failures = Vec::new();
    for (name, setup) in surfaces() {
        let mut labels = untranslated(setup.as_ref());
        labels.retain(|l| !USER_TEXT.contains(&(name.as_str(), l.as_str())));
        if !labels.is_empty() {
            failures.push(format!("{name}: {labels:?}"));
        }
    }
    assert!(failures.is_empty(), "labels drawn in English although Spanish has them:\n{}", failures.join("\n"));
}

/// Prints every surface's labels that read the same in both languages:
/// `cargo test -p lamina-ui-egui --lib -- --ignored --nocapture untranslated_report`.
/// Words that read the same in Spanish, and text that belongs to the document or to the user's
/// machine rather than to the interface (a new deck's names, the example slide, font names).
const SAME_IN_SPANISH: &[&str] = &[
    "Atlas",
    "Audio",
    "Aurora",
    "Bauhaus",
    "Claude",
    "claude-sonnet-5-5",
    "Color",
    "Color:",
    "Content Placeholder 2",
    "Decimal",
    "General",
    "Horizontal",
    "Inter",
    "Lámina",
    "Lámina 2",
    "Lámina 3",
    "Lámina 4",
    "About Lámina",
    "Material",
    "Normal",
    "Plan",
    "Presentation1",
    "“Presentation1”?",
    "https://",
    "Resize panel",
    "Title 1",
    "Vertical",
    "X",
    "Zoom",
    "Zoom options",
];

/// Surfaces that list data rather than interface text: the shortcut keys, the installed fonts, the
/// languages in their own name, the autocorrect entries and the About credits.
const DATA_SURFACES: &[&str] = &["dialog about", "dialog autocorrect", "dialog language", "dialog replaceFonts", "dialog shortcuts"];

/// Text the document or the user's settings hold, shown as it was typed: the new deck's author
/// and the title of its first slide in the outline, and the shortcut dialog's key names.
const USER_TEXT: &[(&str, &str)] =
    &[("view outline", "Title"), ("file Options", "Presenter"), ("dialog preferences", "Presenter"), ("dialog shortcuts", "Tab")];

/// A label with words in it that is drawn the same in both languages and that the Spanish table
/// has no row for: it never went through the table at all.
fn without_a_row(setup: &dyn Fn(&mut SlideApp)) -> Vec<String> {
    let has_words = |label: &str| label.split(|c: char| !c.is_ascii_alphabetic()).any(|w| w.len() >= 3);
    same_in_both(setup)
        .into_iter()
        .filter(|label| has_words(label) && !SAME_IN_SPANISH.contains(&label.as_str()))
        .filter(|label| !label.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .collect()
}

/// A screen that draws a label with no Spanish row shows English to everyone who runs Lámina in
/// Spanish; a word that is the same in both languages is listed in `SAME_IN_SPANISH`.
#[test]
fn spanish_interface_has_no_label_without_a_row() {
    let mut failures = Vec::new();
    for (name, setup) in surfaces() {
        if DATA_SURFACES.contains(&name.as_str()) {
            continue;
        }
        let mut labels = without_a_row(setup.as_ref());
        labels.retain(|l| !USER_TEXT.contains(&(name.as_str(), l.as_str())));
        if !labels.is_empty() {
            failures.push(format!("{name}: {labels:?}"));
        }
    }
    assert!(failures.is_empty(), "labels drawn in English with no Spanish row:\n{}", failures.join("\n"));
}

#[test]
#[ignore = "a report, not a check"]
fn untranslated_report() {
    for (name, setup) in surfaces() {
        println!("== {name}");
        for label in same_in_both(setup.as_ref()) {
            let note = if Language::Es.tr(&label) != label.as_str() { " (has a Spanish row)" } else { "" };
            println!("   {label:?}{note}");
        }
    }
}

/// A new two-slide deck drawn in `language`, with `setup` applied.
fn harness(language: Language, setup: &dyn Fn(&mut SlideApp)) -> Harness<'static, SlideApp> {
    let mut s = Session::with_new();
    s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
    let mut app = SlideApp::new(s, Services::default());
    app.ui.language = Some(language);
    setup(&mut app);
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).with_accessibility_check(false).build_ui_state(
        |ui, app: &mut SlideApp| {
            app.logic(ui.ctx());
            app.ui(ui);
        },
        app,
    );
    h.run_steps(4);
    h
}

/// How many times each text is on screen: a menu's Cut is news even with a Cut in the ribbon.
fn counts(h: &Harness<'_, SlideApp>) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for node in h.root().children_recursive() {
        let n = node.accesskit_node();
        for text in [n.label(), n.value()].into_iter().flatten() {
            *out.entry(text.trim().to_owned()).or_default() += 1;
        }
    }
    out.remove("");
    out
}

/// The texts on screen now that were not there `before`, or not as many times.
fn added(h: &Harness<'_, SlideApp>, before: &BTreeMap<String, usize>) -> BTreeSet<String> {
    counts(h).into_iter().filter(|(text, n)| before.get(text).is_none_or(|b| n > b)).map(|(text, _)| text).collect()
}

/// What a right-click at `at` adds to the screen.
fn right_click_menu(language: Language, setup: &dyn Fn(&mut SlideApp), at: egui::Pos2) -> BTreeSet<String> {
    let mut h = harness(language, setup);
    let before = counts(&h);
    h.event(egui::Event::PointerMoved(at));
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE });
        h.run_steps(2);
    }
    added(&h, &before)
}

/// The menus behind the right button never open on the surfaces above, so Cut, Copy and Paste
/// once stayed in English there. Every one of them reads in Spanish.
#[test]
fn right_click_menus_read_in_spanish() {
    const SHAPE: &str = "Hello";
    let shape = |app: &mut SlideApp| {
        app.session.execute("shape.insert", &json!({"preset": "rect", "rect": [0.0, 0.0, 960.0, 540.0], "text": SHAPE})).unwrap();
    };
    let editing = move |app: &mut SlideApp| {
        shape(app);
        app.session.execute("text.edit", &json!({})).unwrap();
    };
    let canvas = egui::pos2(760.0, 500.0);
    let thumbnail = egui::pos2(110.0, 260.0);
    let menus: [(&str, &dyn Fn(&mut SlideApp), egui::Pos2, &str); 4] = [
        ("empty slide", &|_: &mut SlideApp| {}, canvas, "Cortar"),
        ("shape", &shape, canvas, "Cortar"),
        ("text being edited", &editing, canvas, "Viñetas"),
        ("slide thumbnail", &|_: &mut SlideApp| {}, thumbnail, "Nueva diapositiva"),
    ];
    for (name, setup, at, expected) in menus {
        let en = right_click_menu(Language::En, setup, at);
        let es = right_click_menu(Language::Es, setup, at);
        assert!(es.contains(expected), "{name}: the menu opened with {expected:?}: {es:?}");
        let same: Vec<&String> = en.intersection(&es).filter(|l| !SAME_IN_SPANISH.contains(&l.as_str()) && l.as_str() != SHAPE).collect();
        assert!(same.is_empty(), "{name}: drawn in English on a Spanish interface: {same:?}");
    }
}

/// The galleries draw names that live in the engine and the shared drawing library, so a new
/// shape, effect or layout there needs its Spanish here.
#[test]
fn every_gallery_name_has_spanish() {
    use lamina_engine::cmd::{artistic, picture_style, recolor, smartart};
    let mut names: Vec<String> = Vec::new();
    let mut add = |labels: &mut dyn Iterator<Item = &str>| names.extend(labels.map(str::to_owned));
    add(&mut lamina_geom::preset::CATALOG.iter().map(|p| p.label));
    add(&mut lamina_geom::warp::CATALOG.iter().map(|p| p.label));
    add(&mut lamina_engine::tools::FREEFORM_TOOLS.iter().map(|(_, l)| *l));
    add(&mut lamina_engine::icons::icons().iter().flat_map(|i| [i.label, i.category]));
    add(&mut smartart::LAYOUTS.iter().chain(&smartart::STYLES).chain(&smartart::COLORS).map(|(_, l)| *l));
    add(&mut picture_style::STYLES.iter().chain(artistic::EFFECTS).map(|(_, l)| *l));
    add(&mut recolor::presets().iter().map(|(_, l)| l.as_str()));
    add(&mut lamina_model::defaults::SLIDE_SIZES.iter().map(|(l, _, _)| *l));
    add(&mut lamina_color::STANDARD_COLORS.iter().map(|(_, l)| *l));
    let missing: Vec<&String> = names.iter().filter(|n| Language::Es.tr(n) == n.as_str() && !SAME_IN_SPANISH.contains(&n.as_str())).collect();
    assert!(missing.is_empty(), "no Spanish for {missing:?}");
}

/// The enabled buttons of the ribbon, in reading order.
fn ribbon_buttons(h: &Harness<'_, SlideApp>) -> usize {
    ribbon_button_nodes(h).count()
}

fn ribbon_button_nodes<'h>(h: &'h Harness<'_, SlideApp>) -> impl Iterator<Item = egui_kittest::Node<'h>> {
    const RIBBON_BOTTOM: f32 = 190.0;
    const TABS_BOTTOM: f32 = 70.0;
    h.root().children_recursive().filter(|n| {
        let node = n.accesskit_node();
        node.role() == egui::accesskit::Role::Button
            && !node.is_disabled()
            && node.bounding_box().is_some()
            && n.rect().min.y > TABS_BOTTOM
            && n.rect().max.y < RIBBON_BOTTOM
    })
}

/// What clicking the ribbon's `i`-th button adds to the screen: a menu, a gallery or a dialog.
fn behind_button(language: Language, setup: &dyn Fn(&mut SlideApp), i: usize) -> (String, BTreeSet<String>) {
    let mut h = harness(language, setup);
    let before = counts(&h);
    let name = {
        let Some(node) = ribbon_button_nodes(&h).nth(i) else { return Default::default() };
        node.click();
        node.accesskit_node().label().unwrap_or_default()
    };
    h.run_steps(3);
    (name, added(&h, &before))
}

/// Prints what every ribbon button opens that still reads in English:
/// `cargo test -p lamina-ui-egui --lib -- --ignored --nocapture ribbon_menus_report`.
#[test]
#[ignore = "a report, not a check"]
fn ribbon_menus_report() {
    let shape = "shape.insert";
    let tabs = crate::ribbon::TABS.iter().copied().map(|tab| (tab, shape));
    let contextual = [
        ("Shape Format", shape),
        ("Table Design", "insert.table"),
        ("Layout", "insert.table"),
        ("Diagram Design", "smartArt.insert"),
        ("Picture Format", shape),
    ];
    let workers: Vec<_> = tabs
        .chain(contextual)
        .map(|(tab, insert)| {
            std::thread::spawn(move || {
                let setup = move |app: &mut SlideApp| {
                    let params = match insert {
                        "shape.insert" => json!({"preset": "rect", "rect": [100.0, 100.0, 300.0, 120.0], "text": "Hello"}),
                        "insert.table" => json!({"rows": 2, "cols": 2}),
                        _ => json!({"kind": "process"}),
                    };
                    app.session.execute(insert, &params).unwrap();
                    app.ui.tab = tab.to_string();
                };
                for i in 0..ribbon_buttons(&harness(Language::En, &setup)) {
                    let both = std::panic::catch_unwind(|| (behind_button(Language::En, &setup, i), behind_button(Language::Es, &setup, i)));
                    let Ok(((name, en), (_, es))) = both else {
                        println!("== {tab} / {i}: not drawn");
                        continue;
                    };
                    let words = |l: &str| l.chars().filter(char::is_ascii_alphabetic).count() > 2;
                    let same: Vec<&String> = en.intersection(&es).filter(|l| !SAME_IN_SPANISH.contains(&l.as_str()) && words(l)).collect();
                    if !same.is_empty() {
                        println!("== {tab} / {name}: {same:?}");
                    }
                }
            })
        })
        .collect();
    for worker in workers {
        worker.join().unwrap();
    }
}
