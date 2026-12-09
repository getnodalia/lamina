//! Interface language selection and translation. `t` translates an English interface string into
//! the language of the frame being drawn. The Spanish lives in `es.rs`, sorted by its English; the
//! other languages are `i18n/<code>.tsv` catalogs (`english<TAB>translation`, `\\n \\t \\\\` escapes),
//! read the first time a language is drawn.
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::OnceLock};

mod es;
#[cfg(test)]
mod catalog_tests;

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
    pub const ALL: [Self; 30] = [Self::En, Self::Es, Self::Ar, Self::Bg, Self::Bs, Self::Cs, Self::Da, Self::De, Self::Fi, Self::Fr, Self::He, Self::Hu, Self::Id, Self::It, Self::Ja, Self::Ka, Self::Ko, Self::Nb, Self::Nl, Self::Pl, Self::PtBr, Self::Ro, Self::Ru, Self::Sr, Self::Sv, Self::Tr, Self::Uk, Self::Vi, Self::ZhHans, Self::ZhHant];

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

/// Translate an English interface string into the current frame's language.
/// "3 of 8" in the frame's language.
pub fn of(n: usize, total: usize) -> String {
    match current() {
        Language::Es => format!("{n} de {total}"),
        _ => format!("{n} of {total}"),
    }
}

/// "Slide 3 of 8" in the frame's language.
pub fn slide_of(n: usize, total: usize) -> String {
    format!("{} {}", t("Slide"), of(n, total))
}

pub fn t(english: &str) -> &str {
    current().tr(english)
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
}
