//! Interface language selection and translation. `t` translates an English interface string into
//! the language of the frame being drawn; the Spanish lives in `es.rs`, sorted by its English.
use serde::{Deserialize, Serialize};

mod es;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    En,
    Es,
}

impl Language {
    /// Resolve an interface locale; unsupported locales use English.
    pub fn from_locale(locale: &str) -> Self {
        let language = locale.split(['-', '_', '.']).next().unwrap_or("");
        if language.eq_ignore_ascii_case("es") { Self::Es } else { Self::En }
    }

    /// Use the host locale when no explicit preference has been saved.
    pub fn system() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            static LANGUAGE: std::sync::OnceLock<Language> = std::sync::OnceLock::new();
            *LANGUAGE.get_or_init(|| Self::from_locale(&sys_locale::get_locale().unwrap_or_default()))
        }
        #[cfg(target_arch = "wasm32")]
        {
            Self::En
        }
    }

    /// The Spanish for an English interface string, or the English when there is none.
    pub fn tr(self, english: &str) -> &str {
        if self != Self::Es {
            return english;
        }
        static SPANISH: std::sync::OnceLock<std::collections::HashMap<&'static str, &'static str>> = std::sync::OnceLock::new();
        SPANISH.get_or_init(|| es::TABLE.iter().copied().collect()).get(english).copied().unwrap_or(english)
    }
}

thread_local! {
    /// The language this thread's frame is drawn in. Each test harness runs on its own thread, so
    /// one test drawing in Spanish never changes another's labels.
    static CURRENT: std::cell::Cell<Language> = const { std::cell::Cell::new(Language::En) };
}

/// Draw the rest of this frame in `language`. Called once at the start of every UI pass.
pub fn set_current(language: Language) {
    CURRENT.with(|c| c.set(language));
}

/// The language the current frame is drawn in.
pub fn current() -> Language {
    CURRENT.with(std::cell::Cell::get)
}

/// Translate an English interface string into the current frame's language.
/// "3 of 8" in the frame's language.
pub fn of(n: usize, total: usize) -> String {
    match current() {
        Language::Es => format!("{n} de {total}"),
        Language::En => format!("{n} of {total}"),
    }
}

/// "Slide 3 of 8" in the frame's language.
pub fn slide_of(n: usize, total: usize) -> String {
    format!("{} {}", t("Slide"), of(n, total))
}

pub fn t(english: &str) -> &str {
    current().tr(english)
}

/// The renderer's hook for placeholder prompts (`RenderOpts::prompts`) in the language of the frame
/// being drawn, or `None` for the built-in English. The language is settled here, on the interface
/// thread: the renderer may draw on worker threads, which have no frame language of their own.
pub fn prompts() -> Option<fn(&'static str) -> &'static str> {
    fn spanish(english: &'static str) -> &'static str {
        Language::Es.tr(english)
    }
    match current() {
        Language::Es => Some(spanish),
        Language::En => None,
    }
}

/// Translate a sentence with named placeholders and fill them in: `tf("Saved {name}", &[("name", &n)])`.
/// The English template is the table key, so a placeholder keeps its name in every language.
pub fn tf(english: &str, args: &[(&str, &dyn std::fmt::Display)]) -> String {
    let mut out = t(english).to_string();
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), &value.to_string());
    }
    out
}

/// Translate a finished message: a command's error or a notice the engine composed, which reaches
/// the interface already filled in ("photo.xyz is not a picture"). The whole text is looked up
/// first, then as an instance of a table row with placeholders, then sentence by sentence; what
/// no row covers stays in English.
pub fn message(text: &str) -> String {
    match current() {
        Language::En => text.to_string(),
        Language::Es => translate_message(text, 0).unwrap_or_else(|| {
            let sentences: Vec<&str> = text.split_inclusive(". ").collect();
            sentences
                .iter()
                .map(|s| translate_message(s.trim_end(), 0).map_or_else(|| (*s).to_string(), |t| if s.ends_with(' ') { t + " " } else { t }))
                .collect()
        }),
    }
}

/// A message inside a message ("command … is not available right now: select a picture") is
/// translated too, at most this deep.
const MAX_NESTED_MESSAGES: usize = 3;

fn translate_message(text: &str, depth: usize) -> Option<String> {
    let whole = t(text);
    if whole != text {
        return Some(whole.to_string());
    }
    if depth >= MAX_NESTED_MESSAGES {
        return None;
    }
    let (template, values) = templates()
        .iter()
        .filter_map(|template| fill_of(template, text).map(|values| (template, values)))
        // The row that says most of the message itself is the one it was made from.
        .max_by_key(|(template, _)| template.literals.iter().map(|l| l.len()).sum::<usize>())?;
    let values: Vec<(&str, String)> =
        template.names.iter().zip(values).map(|(name, v)| (*name, translate_message(v, depth + 1).unwrap_or_else(|| v.to_string()))).collect();
    let args: Vec<(&str, &dyn std::fmt::Display)> = values.iter().map(|(n, v)| (*n, v as &dyn std::fmt::Display)).collect();
    Some(tf(template.english, &args))
}

/// A table row with placeholders, split at them: `literals` has one more entry than `names`.
struct Template {
    english: &'static str,
    literals: Vec<&'static str>,
    names: Vec<&'static str>,
}

/// A row with fewer fixed letters than this would match unrelated messages ("{a} and {b}").
const MIN_TEMPLATE_LETTERS: usize = 9;

fn templates() -> &'static [Template] {
    static TEMPLATES: std::sync::OnceLock<Vec<Template>> = std::sync::OnceLock::new();
    TEMPLATES.get_or_init(|| es::TABLE.iter().filter_map(|(english, _)| template(english)).collect())
}

fn template(english: &'static str) -> Option<Template> {
    let (mut literals, mut names, mut rest) = (vec![], vec![], english);
    while let Some((before, after)) = rest.split_once('{') {
        let (name, tail) = after.split_once('}')?;
        literals.push(before);
        names.push(name);
        rest = tail;
    }
    literals.push(rest);
    let letters: usize = literals.iter().map(|l| l.chars().filter(|c| c.is_alphabetic()).count()).sum();
    (!names.is_empty() && letters >= MIN_TEMPLATE_LETTERS).then_some(Template { english, literals, names })
}

/// The values that fill `template` to make `text`, or `None` when it was not made from it.
fn fill_of<'t>(template: &Template, text: &'t str) -> Option<Vec<&'t str>> {
    let (first, following) = template.literals.split_first()?;
    let mut rest = text.strip_prefix(*first)?;
    let mut values = Vec::with_capacity(template.names.len());
    for (i, literal) in following.iter().enumerate() {
        // The last piece must end the text; the others stop at their first occurrence.
        let at =
            if i + 1 == following.len() { rest.len().checked_sub(literal.len()).filter(|_| rest.ends_with(literal))? } else { rest.find(literal)? };
        let value = rest.get(..at)?;
        if value.is_empty() {
            return None;
        }
        values.push(value);
        rest = rest.get(at + literal.len()..)?;
    }
    Some(values)
}

/// Makes the system's language the proofing language of text that names none (Review ›
/// Language still sets it per run). Called once by the desktop app at startup.
pub fn use_system_proofing_language() {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(tag) = sys_locale::get_locale().as_deref().and_then(lamina_engine::spell::tag_from_locale) {
        lamina_engine::spell::set_default_language(&tag);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::Language;

    #[test]
    fn tf_translates_the_template_then_fills_the_names() {
        super::set_current(Language::En);
        assert_eq!(super::tf("{n} slides per page", &[("n", &3)]), "3 slides per page");
        super::set_current(Language::Es);
        assert_eq!(super::tf("{n} slides per page", &[("n", &3)]), "3 diapositivas por página");
        super::set_current(Language::En);
    }

    #[test]
    fn messages_the_engine_filled_in_are_translated() {
        super::set_current(Language::Es);
        assert_eq!(super::message("nothing to undo"), "no hay nada que deshacer");
        assert_eq!(super::message("a.xyz is not a picture"), "a.xyz no es una imagen");
        assert_eq!(
            super::message("command `picture.crop` is not available right now: select a picture"),
            "No disponible ahora: selecciona una imagen"
        );
        assert_eq!(
            super::message(
                "2 slides in this file couldn't be read and were left out. It was opened as a repaired copy; save it under a new name to keep the original file."
            ),
            "2 diapositivas de este archivo no se han podido leer y se han omitido. Se ha abierto como copia reparada; guárdala con otro nombre para conservar el archivo original."
        );
        assert_eq!(super::message("something nobody wrote a row for"), "something nobody wrote a row for");
        super::set_current(Language::En);
        assert_eq!(super::message("a.xyz is not a picture"), "a.xyz is not a picture");
    }

    #[test]
    fn saved_language_round_trips_and_old_settings_default_to_automatic() {
        let old: crate::UiState = serde_json::from_str("{}").unwrap();
        assert_eq!(old.language, None);
        let ui = crate::UiState { language: Some(Language::Es), ..Default::default() };
        let restored: crate::UiState = serde_json::from_str(&serde_json::to_string(&ui).unwrap()).unwrap();
        assert_eq!(restored.language, Some(Language::Es));
    }

    #[test]
    fn locale_and_fallback() {
        assert_eq!(Language::from_locale("es_ES.UTF-8"), Language::Es);
        assert_eq!(Language::from_locale("ES-MX"), Language::Es);
        assert_eq!(Language::from_locale("en-US"), Language::En);
        assert_eq!(Language::Es.tr("Preferences"), "Preferencias");
        assert_eq!(Language::Es.tr("Transitions"), "Transiciones");
        assert_eq!(Language::En.tr("Transitions"), "Transitions");
        assert_eq!(Language::Es.tr("not translated"), "not translated");
    }

    #[test]
    fn spanish_ribbon_labels_keep_the_original_tab_identity() {
        use egui_kittest::{Harness, kittest::Queryable};

        let mut app = crate::SlideApp::new(lamina_engine::Session::with_new(), crate::Services::default());
        app.ui.language = Some(Language::Es);
        let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_ui_state(
            |ui, app: &mut crate::SlideApp| {
                app.logic(ui.ctx());
                app.ui(ui);
            },
            app,
        );
        h.run_steps(3);
        h.get_by_label("Insertar").click();
        h.run_steps(3);
        assert_eq!(h.state().ui.tab, "Insert");
        assert!(h.query_by_label("Archivo").is_some());
    }

    #[test]
    fn spanish_table_is_sorted_unique_and_keeps_the_shape_of_each_label() {
        for pair in super::es::TABLE.windows(2) {
            assert!(pair[0].0 < pair[1].0, "{:?} must come before {:?}, once", pair[1].0, pair[0].0);
        }
        for (en, es) in super::es::TABLE {
            assert!(!es.trim().is_empty() && en != es, "{en:?}");
            assert_eq!(en.matches('\n').count(), es.matches('\n').count(), "{en:?} -> {es:?}: ribbon labels keep their two lines");
            assert_eq!(en.ends_with('…'), es.ends_with('…'), "{en:?} -> {es:?}: a dialog stays marked with …");
            assert_eq!(en.ends_with(':'), es.ends_with(':'), "{en:?} -> {es:?}");
        }
    }

    #[test]
    fn the_home_tab_and_its_buttons_read_in_spanish() {
        use egui_kittest::{Harness, kittest::Queryable};

        let mut app = crate::SlideApp::new(lamina_engine::Session::with_new(), crate::Services::default());
        app.ui.language = Some(Language::Es);
        let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_ui_state(
            |ui, app: &mut crate::SlideApp| {
                app.logic(ui.ctx());
                app.ui(ui);
            },
            app,
        );
        h.run_steps(3);
        assert!(h.query_all_by_label_contains("Pegar").next().is_some());
        assert!(h.query_all_by_label_contains("Paste").next().is_none());
        assert!(h.query_all_by_label_contains("Nueva").next().is_some());
        assert_eq!(super::current(), Language::Es);
        super::set_current(Language::En);
        assert_eq!(super::t("Paste"), "Paste");
        assert_eq!(super::slide_of(3, 8), "Slide 3 of 8");
        super::set_current(Language::Es);
        assert_eq!(super::slide_of(3, 8), "Diapositiva 3 de 8");
    }

    /// Every built-in placeholder prompt and every layout name of a new presentation has its
    /// Spanish: none of them is shown in English on a Spanish interface.
    #[test]
    fn placeholder_prompts_and_built_in_layout_names_have_spanish() {
        use lamina_model::PhType;
        let kinds = [
            PhType::Title,
            PhType::CtrTitle,
            PhType::SubTitle,
            PhType::Body,
            PhType::Obj,
            PhType::Chart,
            PhType::Table,
            PhType::ClipArt,
            PhType::Diagram,
            PhType::Media,
            PhType::Picture,
            PhType::Date,
            PhType::Footer,
            PhType::Header,
        ];
        for kind in kinds {
            let english = kind.prompt();
            assert_ne!(Language::Es.tr(english), english, "{english:?} has no Spanish");
        }
        let session = lamina_engine::Session::with_new();
        let doc = &session.active().expect("a new presentation").doc;
        let layouts: Vec<&str> = doc.masters.iter().flat_map(|m| m.layouts.iter().map(|l| l.name.as_str())).collect();
        assert!(layouts.len() >= 11, "{layouts:?}");
        for name in layouts {
            assert_ne!(Language::Es.tr(name), name, "layout {name:?} has no Spanish");
        }
        for label in ["Reuse Slides…", "Reuse Slides (Keep Source Formatting)…", "Click to add first slide"] {
            assert_ne!(Language::Es.tr(label), label, "{label:?} has no Spanish");
        }
    }

    /// The editor draws an empty placeholder's prompt in the interface language: the same slide
    /// drawn with the Spanish prompts differs from the English one, and from one without prompts.
    #[test]
    fn the_editor_draws_placeholder_prompts_in_the_interface_language() {
        let session = lamina_engine::Session::with_new();
        let doc = &session.active().expect("a new presentation").doc;
        let draw = |prompts| {
            let opts = lamina_render::RenderOpts { scale: 0.5, edit: true, prompts, ..Default::default() };
            lamina_render::render_slide(doc, 0, &opts)
        };
        super::set_current(Language::Es);
        let hook = super::prompts();
        assert_eq!(hook.map(|tr| tr("Click to add title")), Some("Haz clic para añadir un título"));
        let spanish = draw(hook);
        super::set_current(Language::En);
        assert!(super::prompts().is_none(), "English draws the built-in prompts");
        let english = draw(super::prompts());
        let plain = draw(None);
        assert!(english.pixels == plain.pixels, "English prompts are the built-in ones");
        assert!(spanish.pixels != english.pixels, "the Spanish prompts must be drawn");
    }
}
