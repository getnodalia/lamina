//! Interface language selection and translation. `t` translates an English interface string into
//! the language of the frame being drawn. The Spanish lives in `es.rs`, sorted by its English; the
//! other languages are `i18n/<code>.tsv` catalogs (`english<TAB>translation`, `\\n \\t \\\\` escapes),
//! read the first time a language is drawn.
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::OnceLock};

#[cfg(test)]
mod catalog_tests;
mod es;

/// The interface languages. Saved in the preferences by their code (`en`, `pt-br`, `zh-hans`…).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Language {
    En,
    Es,
    Ar,
    Bg,
    Bs,
    Cs,
    Da,
    De,
    Fi,
    Fr,
    He,
    Hu,
    Id,
    It,
    Ja,
    Ka,
    Ko,
    Nb,
    Nl,
    Pl,
    PtBr,
    Ro,
    Ru,
    Sr,
    Sv,
    Tr,
    Uk,
    Vi,
    ZhHans,
    ZhHant,
}

impl Language {
    /// Every interface language, English first.
    pub const ALL: [Self; 30] = [
        Self::En,
        Self::Es,
        Self::Ar,
        Self::Bg,
        Self::Bs,
        Self::Cs,
        Self::Da,
        Self::De,
        Self::Fi,
        Self::Fr,
        Self::He,
        Self::Hu,
        Self::Id,
        Self::It,
        Self::Ja,
        Self::Ka,
        Self::Ko,
        Self::Nb,
        Self::Nl,
        Self::Pl,
        Self::PtBr,
        Self::Ro,
        Self::Ru,
        Self::Sr,
        Self::Sv,
        Self::Tr,
        Self::Uk,
        Self::Vi,
        Self::ZhHans,
        Self::ZhHant,
    ];

    /// The language's code, as saved in the preferences.
    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Es => "es",
            Self::Ar => "ar",
            Self::Bg => "bg",
            Self::Bs => "bs",
            Self::Cs => "cs",
            Self::Da => "da",
            Self::De => "de",
            Self::Fi => "fi",
            Self::Fr => "fr",
            Self::He => "he",
            Self::Hu => "hu",
            Self::Id => "id",
            Self::It => "it",
            Self::Ja => "ja",
            Self::Ka => "ka",
            Self::Ko => "ko",
            Self::Nb => "nb",
            Self::Nl => "nl",
            Self::Pl => "pl",
            Self::PtBr => "pt-br",
            Self::Ro => "ro",
            Self::Ru => "ru",
            Self::Sr => "sr",
            Self::Sv => "sv",
            Self::Tr => "tr",
            Self::Uk => "uk",
            Self::Vi => "vi",
            Self::ZhHans => "zh-hans",
            Self::ZhHant => "zh-hant",
        }
    }

    /// The language's own name, shown in the picker.
    pub const fn name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::Es => "Español",
            Self::Ar => "العربية",
            Self::Bg => "Български",
            Self::Bs => "Bosanski",
            Self::Cs => "Čeština",
            Self::Da => "Dansk",
            Self::De => "Deutsch",
            Self::Fi => "Suomi",
            Self::Fr => "Français",
            Self::He => "עברית",
            Self::Hu => "Magyar",
            Self::Id => "Bahasa Indonesia",
            Self::It => "Italiano",
            Self::Ja => "日本語",
            Self::Ka => "ქართული",
            Self::Ko => "한국어",
            Self::Nb => "Norsk bokmål",
            Self::Nl => "Nederlands",
            Self::Pl => "Polski",
            Self::PtBr => "Português (Brasil)",
            Self::Ro => "Română",
            Self::Ru => "Русский",
            Self::Sr => "Српски",
            Self::Sv => "Svenska",
            Self::Tr => "Türkçe",
            Self::Uk => "Українська",
            Self::Vi => "Tiếng Việt",
            Self::ZhHans => "简体中文",
            Self::ZhHant => "繁體中文",
        }
    }

    /// Interface languages written right to left.
    pub const fn is_rtl(self) -> bool {
        matches!(self, Self::Ar | Self::He)
    }

    /// Every language in the order the picker lists them: English first (the source language),
    /// then the rest by their own name with accents folded, so Čeština sits under C. Names in
    /// other scripts follow the Latin ones in code point order.
    pub fn for_picker() -> Vec<Self> {
        let mut rest: Vec<Self> = Self::ALL.into_iter().filter(|l| *l != Self::En).collect();
        rest.sort_by_cached_key(|l| name_sort_key(l.name()));
        std::iter::once(Self::En).chain(rest).collect()
    }

    /// Resolve an interface locale (`es_ES.UTF-8`, `zh-Hant-TW`, `iw`…); unsupported locales use English.
    pub fn from_locale(locale: &str) -> Self {
        let tag = locale.to_ascii_lowercase();
        let mut parts = tag.split(['-', '_', '.', '@']);
        let language = parts.next().unwrap_or("");
        let rest: Vec<&str> = parts.collect();
        match language {
            "es" => Self::Es,
            "ar" => Self::Ar,
            "bg" => Self::Bg,
            "bs" => Self::Bs,
            "cs" => Self::Cs,
            "da" => Self::Da,
            "de" => Self::De,
            "fi" => Self::Fi,
            "fr" => Self::Fr,
            "he" | "iw" => Self::He,
            "hu" => Self::Hu,
            "id" | "in" => Self::Id,
            "it" => Self::It,
            "ja" => Self::Ja,
            "ka" => Self::Ka,
            "ko" => Self::Ko,
            "nb" | "no" | "nn" => Self::Nb,
            "nl" => Self::Nl,
            "pl" => Self::Pl,
            "pt" => Self::PtBr,
            "ro" | "mo" => Self::Ro,
            "ru" => Self::Ru,
            "sr" => Self::Sr,
            "sv" => Self::Sv,
            "tr" => Self::Tr,
            "uk" => Self::Uk,
            "vi" => Self::Vi,
            "zh" if rest.iter().any(|p| matches!(*p, "hant" | "tw" | "hk" | "mo")) => Self::ZhHant,
            "zh" => Self::ZhHans,
            _ => Self::En,
        }
    }

    /// Use the host locale when no explicit preference has been saved.
    pub fn system() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            static LANGUAGE: OnceLock<Language> = OnceLock::new();
            *LANGUAGE.get_or_init(|| Self::from_locale(&sys_locale::get_locale().unwrap_or_default()))
        }
        #[cfg(target_arch = "wasm32")]
        {
            Self::En
        }
    }

    /// The catalog text of a language that has one as a file.
    fn catalog_source(self) -> Option<&'static str> {
        match self {
            Self::Ar => Some(include_str!("i18n/ar.tsv")),
            Self::Bg => Some(include_str!("i18n/bg.tsv")),
            Self::Bs => Some(include_str!("i18n/bs.tsv")),
            Self::Cs => Some(include_str!("i18n/cs.tsv")),
            Self::Da => Some(include_str!("i18n/da.tsv")),
            Self::De => Some(include_str!("i18n/de.tsv")),
            Self::Fi => Some(include_str!("i18n/fi.tsv")),
            Self::Fr => Some(include_str!("i18n/fr.tsv")),
            Self::He => Some(include_str!("i18n/he.tsv")),
            Self::Hu => Some(include_str!("i18n/hu.tsv")),
            Self::Id => Some(include_str!("i18n/id.tsv")),
            Self::It => Some(include_str!("i18n/it.tsv")),
            Self::Ja => Some(include_str!("i18n/ja.tsv")),
            Self::Ka => Some(include_str!("i18n/ka.tsv")),
            Self::Ko => Some(include_str!("i18n/ko.tsv")),
            Self::Nb => Some(include_str!("i18n/nb.tsv")),
            Self::Nl => Some(include_str!("i18n/nl.tsv")),
            Self::Pl => Some(include_str!("i18n/pl.tsv")),
            Self::PtBr => Some(include_str!("i18n/pt-br.tsv")),
            Self::Ro => Some(include_str!("i18n/ro.tsv")),
            Self::Ru => Some(include_str!("i18n/ru.tsv")),
            Self::Sr => Some(include_str!("i18n/sr.tsv")),
            Self::Sv => Some(include_str!("i18n/sv.tsv")),
            Self::Tr => Some(include_str!("i18n/tr.tsv")),
            Self::Uk => Some(include_str!("i18n/uk.tsv")),
            Self::Vi => Some(include_str!("i18n/vi.tsv")),
            Self::ZhHans => Some(include_str!("i18n/zh-hans.tsv")),
            Self::ZhHant => Some(include_str!("i18n/zh-hant.tsv")),
            Self::En | Self::Es => None,
        }
    }

    /// The translation of an English interface string, or the English when there is none.
    pub fn tr(self, english: &str) -> &str {
        match self {
            Self::En => english,
            Self::Es => {
                static SPANISH: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
                SPANISH.get_or_init(|| es::TABLE.iter().copied().collect()).get(english).copied().unwrap_or(english)
            }
            _ => catalog(self).get(english).map_or(english, String::as_str),
        }
    }
}

/// The sort key of a language's own name: accents folded, case ignored, so Čeština sorts under C.
fn name_sort_key(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' | 'ā' => 'a',
            'č' | 'ć' | 'ç' => 'c',
            'é' | 'è' | 'ë' | 'ê' | 'ě' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ñ' | 'ň' => 'n',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ř' => 'r',
            'š' | 'ş' | 'ś' => 's',
            'ú' | 'ù' | 'ü' | 'û' | 'ů' => 'u',
            'ž' => 'z',
            other => other.to_lowercase().next().unwrap_or(other),
        })
        .collect()
}

/// A language's catalog, read once from its embedded file.
fn catalog(language: Language) -> &'static HashMap<String, String> {
    static CATALOGS: [OnceLock<HashMap<String, String>>; 30] = [const { OnceLock::new() }; 30];
    CATALOGS[language as usize].get_or_init(|| parse_catalog(language.catalog_source().unwrap_or("")))
}

/// Reads `english<TAB>translation` rows. A row's translation keeps the trailing space of its
/// English: the files store it without, so no line ends in whitespace.
fn parse_catalog(source: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in source.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((english, translation)) = line.split_once('\t') else { continue };
        if translation.is_empty() {
            continue;
        }
        let english = unescape(english);
        let mut translation = unescape(translation);
        let trimmed = english.trim_end();
        translation.push_str(&english[trimmed.len()..]);
        map.insert(english, translation);
    }
    map
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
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

/// "3 of 8" in the frame's language.
pub fn of(n: usize, total: usize) -> String {
    tf("{n} of {total}", &[("n", &n), ("total", &total)])
}

/// "Slide 3 of 8" in the frame's language.
pub fn slide_of(n: usize, total: usize) -> String {
    tf("Slide {n} of {total}", &[("n", &n), ("total", &total)])
}

/// Translate an English interface string into the current frame's language.
pub fn t(english: &str) -> &str {
    current().tr(english)
}

/// The renderer's hook for placeholder prompts (`RenderOpts::prompts`) in the language of the frame
/// being drawn, or `None` for the built-in English. The language is settled here, on the interface
/// thread: the renderer may draw on worker threads, which have no frame language of their own.
pub fn prompts() -> Option<fn(&'static str) -> &'static str> {
    /// One function per language, because the hook is a plain `fn` and carries no state.
    macro_rules! hooks {
        ($($language:ident)*) => {
            match current() {
                Language::En => None,
                $(Language::$language => Some(|english| Language::$language.tr(english)),)*
            }
        };
    }
    hooks!(Es Ar Bg Bs Cs Da De Fi Fr He Hu Id It Ja Ka Ko Nb Nl Pl PtBr Ro Ru Sr Sv Tr Uk Vi ZhHans ZhHant)
}

/// The name printed on a keyboard key ("Backspace"), in the frame's language. The rows are written
/// `key:Backspace`, apart from the words the interface also uses ("Home", "Delete").
pub fn key_name(key: &str) -> String {
    let row = format!("key:{key}");
    let name = t(&row);
    if name == row { key.to_string() } else { name.to_string() }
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
        _ => translate_message(text, 0).unwrap_or_else(|| {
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
