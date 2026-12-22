# Localization parity with PowerPoint

> **Last reviewed:** 2026-12-22 · **Changes:** revision history below · **Target:** Microsoft PowerPoint for Mac 16.113 (Microsoft 365)

Since 0.19.0 the interface can be drawn in 30 languages: English, Spanish and 28 catalogs in
`crates/ui-egui/src/i18n/<code>.tsv`, picked in Preferences › General or followed from the system.
The 28 new catalogs are machine drafts that no native speaker has reviewed. `catalog_tests` checks
their placeholders and that each misses less than 2% of the Spanish table. Still English outside
Spanish: the update window, the AI assistant's prompts and the starter templates' text. Arabic and
Hebrew are not mirrored. Date and time samples have month names for English, Spanish, French,
German, Italian and Portuguese only.

## How the numbers are measured

- **UI strings:** ~1,050 user-visible string literals (measured 2026-10-10: distinct
  capitalized literals in `crates/ui-egui/src`, `crates/engine/src/cmd` and `crates/model/src`,
  including the 226 command labels). A catalog will refine the count; until then percentages are
  against this figure.
- **Script support** is about slide text (what users type and import), separately from the UI:
  bidi and shaping live in `crates/text` (UAX #9, HarfRust, UAX #14 line breaking).
- **PowerPoint's languages:** `Contents/Resources/*.lproj` in PowerPoint 16.113.4: ar, cs, da, de,
  el, en, en_GB, es, es_MX, fi, fr, fr_CA, he, hu, id, it, ja, ko, nl, no, pl, pt (Brazil), pt_PT,
  ru, sk, sv, th, tr, zh_CN, zh_TW (26 languages). PowerPoint for **Mac** has no Hindi or Vietnamese
  UI; PowerPoint for Windows has both.

> The table below was measured before 0.19.0 and its UI-string columns are out of date.

## The twelve key languages

| Language | Code | UI strings translated | Dialogs / tooltips / help | Script support (slide text) | Native review | Status | PowerPoint for Mac UI | Hours to full |
|---|---|---|---|---|---|---|---|---|
| English | en | ~1,050 / ~1,050 (100%) | yes / yes / no help | full | yes | **full** | yes | 0 |
| Simplified Chinese (Mandarin) | zh-Hans | 0 (0%) | no | native candidate optionally embeds LXGW WenKai Lite via nodalia-fonts, with existing per-character fallback; other builds use system CJK fonts (Noto CJK remains excluded); UAX #14 breaking; IME composition (#101); no true vertical layout | no | none | yes | 6–10 (incl. IME) |
| Spanish | es | 0 (0%) | no | full (Latin) | no | none | yes (es, es-MX) | 3–5 |
| Hindi | hi | 0 (0%) | no | Devanagari shaping through HarfRust, untested; no bundled Devanagari font | no | none | **no** (Windows only) | 4–7 |
| Arabic | ar | 0 (0%) | no | bidi, contextual shaping, kashida justification, RTL bullets and caret (#4); **UI not mirrored**; browser export shows boxes (#81) | no | none | yes | 10–16 (incl. UI mirroring) |
| French | fr | 0 (0%) | no | full (Latin) | no | none | yes (fr, fr-CA) | 3–5 |
| Portuguese | pt | 0 (0%) | no | full (Latin) | no | none | yes (pt-BR, pt-PT) | 3–5 |
| Indonesian | id | 0 (0%) | no | full (Latin) | no | none | yes | 3–5 |
| Japanese | ja | 0 (0%) | no | renders with system or nodalia-fonts Japanese faces; IME composition (#101); vertical text is rotated, not laid out vertically | no | none | yes | 4–7 |
| German | de | 0 (0%) | no | full (Latin) | no | none | yes | 3–5 |
| Korean | ko | 0 (0%) | no | system Hangul fonts, in the interface too; IME composition (#101) | no | none | yes | 4–7 |
| Vietnamese | vi | 0 (0%) | no | stacked diacritics through HarfRust | no | none | **no** (Windows only) | 3–5 |

Other languages shipped: **0** (Ukrainian is in review as PR #34). PowerPoint for Mac ships 16 more
than the twelve above: Czech, Danish, Greek, Finnish, Hebrew, Hungarian, Italian, Dutch, Norwegian,
Polish, Russian, Slovak, Swedish, Thai, Turkish and Traditional Chinese.

Per-language hours assume the infrastructure exists: **8–14 h** once for a string catalog (copy a
sibling app's approach, e.g. Pulso's menu and panel catalogs), a language setting that follows
the system (#15), plural and number formatting, and an `xtask` check that every key has a
translation. IME composition landed with #101 (slide text, table cells, notes and text fields;
one undo step per composition, underlined in place); the hours that included it are kept until
the next re-measure.

## Proofing languages

PowerPoint checks spelling in dozens of languages and lets each run carry a proofing language.
Lámina keeps `a:rPr/@lang` on round trip but its spelling check is a small English list of
common misspellings (`crates/engine/src/cmd/review.rs`); see [gaps.md](gaps.md#proofing-spelling-thesaurus-autocorrect).
Review › Language sets the proofing language of the selected text or, with *Whole presentation*,
of every text in the file and the default for new text (`format.languageAll`).

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-12-22 | major | 0.19.0: 28 draft catalogs and a language picker with 30 languages. Awaiting native review. |
| 2026-11-19 | trivial | Spanish interface audit: dialogs, ribbon galleries, panes, status bar and the Backstage Info, Save As and Print pages draw Spanish through `i18n::t`/`tf`. Not yet translated: the date and time samples of the Date & Time dialog (English only in `lamina_text`), accessibility-checker messages from the engine, and the docking label "Resize panel" of the egui panels. Scores unchanged. |
| 2026-11-19 | minor | 0.2.0: Date & Time names in Spanish, French, German, Italian and Portuguese (`lamina_text::datetime`), the dialog starts in the interface language, Header and Footer writes its date in it, and the accessibility checker's messages are translated. Still English: the screen-reader label "Resize panel" of the egui panel dividers (hard-coded in the shared egui). Scores unchanged. |
| 2026-11-25 | trivial | 0.2.1: a kittest walker (`translated_interface_tests`) draws every ribbon tab, view, pane, Backstage page and dialog in English and in Spanish and fails when a label is the same in both although the table has a row, or has no row at all. It found and fixed the Format Shape pane (size, position, margins, text box, effect presets, 3-D presets), the Tabs, Bullets and Theme Colors dialogs, table style names, the spinners' accessible names and the ribbon menus' raw buttons. Scores unchanged. |
| 2026-10-24 | minor | Local 0.37 candidate adds an opt-in native LXGW WenKai Lite glyph fallback and CJK interface-test coverage. This records local implementation only: managed tests, formatting, clippy, wasm-size and native GUI qualification remain pending. Browser font budget and uniform Chinese typography are unchanged. |
| 2026-10-21 | minor | Review › Language can set the proofing language of the whole presentation |
| 2026-10-14 | minor | IME composition in a table cell is underlined in place; the candidate window sits on that cell's caret |
| 2026-10-12 | minor | IME composition for Chinese, Japanese and Korean, and interface text in any installed script (#101) |
| 2026-10-10 | major | Created: twelve-language table, ~1,050 UI strings measured, PowerPoint for Mac's 26 languages from its bundle |
| 2026-12-17 | trivial | 0.16.0: the prompts of empty placeholders ("Click to add title"…), the built-in layout names and Reuse Slides are drawn in the interface language (Spanish); the SmartArt prompt now says "diagram" like the rest of the interface. Evidence: `i18n::tests::placeholder_prompts_and_built_in_layout_names_have_spanish`, `the_editor_draws_placeholder_prompts_in_the_interface_language`. Limits: English and Spanish only; names of layouts that come with a file stay as written. Scores unchanged. |
| 2026-12-22 | trivial | 0.18.3: right-click menus, gallery names (shapes, icons, diagrams, picture styles, warps, colours, slide sizes) and the messages the engine composes are drawn in Spanish (`i18n::message` matches a filled-in message to its row); `translated_interface_tests` opens the right-click menus, checks every gallery name and has a report that opens every ribbon button |
