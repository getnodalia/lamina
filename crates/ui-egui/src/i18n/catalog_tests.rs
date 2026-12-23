#![allow(clippy::unwrap_used, clippy::expect_used)]
use super::{Language, es, parse_catalog};
use std::collections::HashSet;

/// The `{name}` placeholders of a string, sorted.
fn placeholders(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some((_, after)) = rest.split_once('{') {
        if let Some((name, tail)) = after.split_once('}')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            found.push(name.to_string());
            rest = tail;
        } else {
            rest = after;
        }
    }
    found.sort();
    found
}

#[test]
fn every_catalog_keeps_the_placeholders_and_has_no_trailing_whitespace() {
    for language in Language::ALL {
        let Some(source) = language.catalog_source() else { continue };
        for line in source.lines() {
            assert_eq!(line, line.trim_end(), "{} has a line ending in whitespace: {line:?}", language.code());
        }
        for (english, translated) in parse_catalog(source) {
            assert_eq!(placeholders(&english), placeholders(&translated), "{}: placeholders differ in {english:?}", language.code());
            assert_eq!(english.ends_with("\\n"), translated.ends_with("\\n"), "{}: trailing newline differs in {english:?}", language.code());
        }
    }
}

#[test]
fn every_catalog_covers_the_interface() {
    let spanish: HashSet<&str> = es::TABLE.iter().map(|(english, _)| *english).collect();
    for language in Language::ALL {
        if language.catalog_source().is_none() {
            continue;
        }
        let catalog = super::catalog(language);
        let missing: Vec<&&str> = spanish.iter().filter(|english| !catalog.contains_key(**english)).collect();
        assert!(
            missing.len() * 50 < spanish.len(),
            "{} misses {} of {} strings, e.g. {:?}",
            language.code(),
            missing.len(),
            spanish.len(),
            &missing[..missing.len().min(3)]
        );
    }
}

#[test]
fn a_translation_restores_the_trailing_space_of_its_english() {
    let map = parse_catalog("Open \tOtevřít\nTwo\\nlines\tDva\\nřádky\n# comment\n");
    assert_eq!(map["Open "], "Otevřít ");
    assert_eq!(map["Two\nlines"], "Dva\nřádky");
}

#[test]
fn locales_resolve_to_the_languages() {
    for (locale, want) in [
        ("es_ES.UTF-8", Language::Es),
        ("ES-MX", Language::Es),
        ("en-US", Language::En),
        ("pt_PT", Language::PtBr),
        ("no", Language::Nb),
        ("nn-NO", Language::Nb),
        ("iw", Language::He),
        ("in", Language::Id),
        ("mo", Language::Ro),
        ("sr-Latn", Language::Sr),
        ("zh-CN", Language::ZhHans),
        ("zh", Language::ZhHans),
        ("zh-TW", Language::ZhHant),
        ("zh_HK.UTF-8", Language::ZhHant),
        ("zh-Hant-MO", Language::ZhHant),
        ("zh-Hans-SG", Language::ZhHans),
        ("ka_GE", Language::Ka),
        ("xx", Language::En),
        ("", Language::En),
    ] {
        assert_eq!(Language::from_locale(locale), want, "{locale}");
    }
}

#[test]
fn the_picker_lists_every_language_once_with_english_first() {
    let picker = Language::for_picker();
    assert_eq!(picker.len(), Language::ALL.len());
    assert_eq!(picker[0], Language::En);
    let codes: HashSet<&str> = picker.iter().map(|l| l.code()).collect();
    assert_eq!(codes.len(), picker.len());
    assert!(Language::Ar.is_rtl() && Language::He.is_rtl() && !Language::Ja.is_rtl());
}

#[test]
fn a_saved_language_round_trips_by_its_code() {
    for language in Language::ALL {
        let json = serde_json::to_string(&language).unwrap();
        assert_eq!(json, format!("\"{}\"", language.code()));
        assert_eq!(serde_json::from_str::<Language>(&json).unwrap(), language);
    }
}
