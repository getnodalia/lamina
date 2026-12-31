use super::{
    Align2, Backstage, CONTENT_W, Color32, CornerRadius, Icon, Outcome, Page, Rect, RichText, Sense, SlideApp, Stroke, StrokeKind, Tokens, Ui, Value,
    dim, heading, icons, json, pos2, search, theme, vec2,
};

/// A new-presentation tile: a theme preview drawn in code (or a blank slide) over its name.
fn tile(ui: &mut Ui, label: &str, theme: Option<&lamina_model::Theme>, big: bool) -> egui::Response {
    let label = crate::i18n::t(label);
    let t = Tokens::get(ui.ctx());
    let thumb_w = if big { 200.0 } else { 160.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(thumb_w + 16.0, thumb_w * 9.0 / 16.0 + 44.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(4), t.hover);
    }
    let thumb = Rect::from_min_size(rect.min + vec2(8.0, 10.0), vec2(thumb_w, thumb_w * 9.0 / 16.0));
    match theme {
        Some(th) => crate::ribbon::paint_theme_tile(p, thumb, th),
        None => {
            p.rect_filled(thumb, CornerRadius::same(2), Color32::WHITE);
            p.rect_stroke(thumb, CornerRadius::same(2), Stroke::new(1.0, t.separator), StrokeKind::Inside);
        }
    }
    if resp.hovered() {
        p.rect_stroke(thumb, CornerRadius::same(2), Stroke::new(2.0, t.accent), StrokeKind::Outside);
    }
    let galley = p.layout(label.to_string(), theme::font(12.0), t.text, rect.width() - 8.0);
    p.galley(pos2(rect.center().x - galley.size().x / 2.0, thumb.bottom() + 8.0), galley, t.text);
    resp
}

/// The built-in themes and the sample deck, filtered by `query`. False when nothing matched.
fn new_tiles(app: &mut SlideApp, ui: &mut Ui, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    let themes: Vec<lamina_model::Theme> =
        lamina_model::theme::builtin_themes().into_iter().filter(|th| q.is_empty() || th.name.to_lowercase().contains(&q)).collect();
    let sample = q.is_empty() || "sample deck northern lights".contains(&q);
    if themes.is_empty() && !sample {
        return false;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
        for th in themes {
            if tile(ui, &th.name, Some(&th), false).clicked() {
                let _ = app.run("file.new", json!({"theme": th.name}));
            }
        }
        if sample {
            let th = lamina_model::theme::builtin_themes().into_iter().find(|t| t.name == "Lámina");
            if tile(ui, "Sample deck: Northern Lights", th.as_ref(), false).clicked()
                && let Err(e) = lamina_engine::sample::open_sample(&mut app.session)
            {
                app.set_status(e.to_string());
            }
        }
    });
    true
}

/// The language starter decks are shown and written in: the interface's.
fn starter_lang() -> lamina_engine::templates::Lang {
    match crate::i18n::current() {
        crate::i18n::Language::Es => lamina_engine::templates::Lang::Es,
        _ => lamina_engine::templates::Lang::En,
    }
}

fn lang_code(lang: lamina_engine::templates::Lang) -> &'static str {
    match lang {
        lamina_engine::templates::Lang::Es => "es",
        lamina_engine::templates::Lang::En => "en",
    }
}

/// Starter decks whose name, summary, theme or a slide title matches `query`.
fn template_tiles(app: &mut SlideApp, ui: &mut Ui, query: &str) -> bool {
    let lang = starter_lang();
    let list = lamina_engine::templates::matching(query, lang);
    if list.is_empty() {
        return false;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
        for starter in list {
            let theme = lamina_model::theme::builtin_themes().into_iter().find(|th| th.name == starter.theme);
            let text = starter.text(lang);
            if tile(ui, text.name, theme.as_ref(), false).on_hover_text(text.summary).clicked() {
                let _ = app.run("file.new", json!({"template": starter.id, "lang": lang_code(lang)}));
            }
        }
    });
    true
}

/// File name and folder of a recent path, split as text (nothing on disk is read).
pub fn split_path(path: &str) -> (String, String) {
    let p = std::path::Path::new(path);
    let name = p.file_name().and_then(std::ffi::OsStr::to_str).unwrap_or(path).to_string();
    let folder = p.parent().and_then(std::path::Path::to_str).unwrap_or("").to_string();
    (name, folder)
}

/// Recent presentations whose name matches `query`, newest first. Opening one is the user's
/// explicit choice.
fn recent_list(app: &mut SlideApp, ui: &mut Ui, query: &str) {
    let t = Tokens::get(ui.ctx());
    if app.ui.recent.is_empty() {
        dim(ui, "Presentations you open show up here. Use Open to browse for one.");
        return;
    }
    let q = query.trim().to_lowercase();
    let list: Vec<String> = app.ui.recent.iter().filter(|p| q.is_empty() || split_path(p).0.to_lowercase().contains(&q)).cloned().collect();
    if list.is_empty() {
        dim(ui, &crate::i18n::tf("No recent presentations match “{query}”.", &[("query", &query.trim())]));
        return;
    }
    let width = ui.available_width().min(CONTENT_W);
    let thumbnails = app.ui.recent_thumbnails && !cfg!(target_arch = "wasm32");
    // With thumbnails the rows are taller and their text starts after a slide's width, for the
    // files that have none too, so the names stay in one column.
    let (row_h, text_x) = if thumbnails { (54.0, 88.0) } else { (44.0, 44.0) };
    crate::recent_thumbs::set_enabled(thumbnails);
    for path in list {
        let missing = !app.recent_exists(&path);
        let thumb = if missing { None } else { crate::recent_thumbs::get(ui.ctx(), &path) };
        let (name, folder) = split_path(&path);
        let (rect, resp) = ui.allocate_exact_size(vec2(width, row_h), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(rect, CornerRadius::same(3), t.hover);
        }
        let ink = if missing { t.text_dim } else { t.text };
        // The row is as wide as the page's content, which a narrow window clips: keep the mark
        // and the remove button inside the visible part of the row.
        let visible_right = rect.right().min(ui.clip_rect().right() - 6.0);
        {
            let p = ui.painter();
            let mark = pos2(rect.left() + text_x / 2.0 - 2.0, rect.center().y);
            match thumb {
                Some((id, size)) if size.x > 0.0 && size.y > 0.0 => {
                    let at = Rect::from_center_size(mark, size * (72.0 / size.x).min(42.0 / size.y));
                    p.image(id, at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), egui::Color32::WHITE);
                    p.rect_stroke(at, 2.0, egui::Stroke::new(1.0, t.separator), egui::StrokeKind::Outside);
                }
                _ => icons::paint(p, Rect::from_center_size(mark, vec2(22.0, 22.0)), Icon::Slide, ink, false),
            }
            p.text(pos2(rect.left() + text_x, rect.center().y - 8.0), Align2::LEFT_CENTER, &name, theme::font(13.0), ink);
            p.text(pos2(rect.left() + text_x, rect.center().y + 9.0), Align2::LEFT_CENTER, &folder, theme::font(11.0), t.text_dim);
            // A missing file says so before it is clicked (#172).
            if missing {
                p.text(pos2(visible_right - 82.0, rect.center().y), Align2::RIGHT_CENTER, crate::i18n::t("(missing)"), theme::font(11.0), t.text_dim);
            }
        }
        let resp = if missing {
            resp.on_hover_text(crate::i18n::tf("{path} — this file can't be found", &[("path", &path)]))
        } else {
            resp.on_hover_text(&path)
        };
        // Remove from the list: a real labelled widget on top of the row, with a code-drawn icon
        // (a text glyph would need a font that has it).
        let x = ui.allocate_rect(
            Rect::from_min_max(pos2(visible_right - 32.0, rect.top() + 5.0), pos2(visible_right, rect.bottom() - 5.0)),
            Sense::click(),
        );
        x.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::t("Remove from Recent")));
        if x.hovered() {
            ui.painter().rect_filled(x.rect, CornerRadius::same(3), t.hover);
        }
        icons::paint(ui.painter(), Rect::from_center_size(x.rect.center(), vec2(14.0, 14.0)), Icon::Close, t.text_dim, false);
        if x.on_hover_text(crate::i18n::t("Remove from Recent")).clicked() {
            app.forget_recent(&path);
        }
        if resp.clicked() {
            app.open_path_in_background(&path);
        }
    }
}

/// A row of a page's own list on the left (Open's places, Export's tasks): filled when chosen,
/// with no outline, like the File menu's own rows.
pub(super) fn place_row(ui: &mut Ui, icon: Icon, label: &str, selected: bool, width: f32) -> egui::Response {
    let label = crate::i18n::t(label);
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 40.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, CornerRadius::same(10), t.selected);
    } else if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(10), t.hover);
    }
    icons::paint(p, Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), vec2(20.0, 20.0)), icon, t.text, false);
    p.text(pos2(rect.left() + 42.0, rect.center().y), Align2::LEFT_CENTER, label, theme::font(13.5), t.text);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A command with what it does under its name (Info, About): the office apps' action card.
pub(super) fn task(ui: &mut Ui, icon: Icon, title: &str, detail: &str, enabled: bool) -> bool {
    let look = super::look(ui);
    let action = nodalia_theme::office_file::Action::new(icon.ndl_name(), crate::i18n::t(title), crate::i18n::t(detail)).enabled(enabled);
    let clicked = nodalia_theme::office_file::action(ui, &look, &action).clicked();
    ui.add_space(8.0);
    clicked
}

// ---------------------------------------------------------------- pages

/// The starter decks Home offers after the blank presentation (the rest are on New).
const HOME_STARTERS: [&str; 4] = ["pitch", "lesson", "briefing", "field notes"];

/// Home: the last presentation, large, to carry on with; a few ways to start a new one; the recent
/// presentations as a table with a search field (`nodalia_theme::office_home`, the page the
/// Nodalia office apps share). The same page is the start screen.
pub(super) fn home(app: &mut SlideApp, ui: &mut Ui, bs: &mut Backstage, out: &mut Outcome) {
    use nodalia_theme::office_home::{self, Act};
    let words = office_home::words(crate::i18n::current().code());
    let lang = starter_lang();
    let starters: Vec<_> = HOME_STARTERS.iter().filter_map(|id| lamina_engine::templates::find(id)).collect();
    let themes = lamina_model::theme::builtin_themes();
    let draws: Vec<_> = starters
        .iter()
        .map(|starter| {
            let theme = themes.iter().find(|th| th.name == starter.theme);
            move |p: &egui::Painter, r: Rect| {
                if let Some(theme) = theme {
                    // The page draws the outline: the tile's own stays outside.
                    crate::ribbon::paint_theme_tile(p, r.expand(1.0), theme);
                }
            }
        })
        .collect();
    let details = [words.pitch, words.lesson, words.briefing, words.field_notes];
    let mut starts = vec![office_home::Start { name: crate::i18n::t("Blank Presentation"), detail: words.blank, draw: None }];
    for ((starter, detail), draw) in starters.iter().zip(details).zip(&draws) {
        starts.push(office_home::Start { name: starter.text(lang).name, detail, draw: Some(draw) });
    }
    let recent = app.ui.recent.clone();
    // Why a file didn't open, among others: the status bar is hidden behind this page (#172).
    let note = app.fresh_status().unwrap_or_default();
    if !note.is_empty() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
    }
    let home = office_home::Home { starts: &starts, recent: &recent, note: &note, ..office_home::Home::new(words, office_home::Shape::Slide) };
    crate::recent_thumbs::set_enabled(app.ui.recent_thumbnails && !cfg!(target_arch = "wasm32"));
    let shown = office_home::home(ui, &super::look(ui), &home, &mut bs.home, &mut |ctx, path, large| {
        if large { crate::recent_thumbs::large(ctx, path) } else { crate::recent_thumbs::get(ctx, path) }
    });
    ui.add_space(30.0);
    ui.hyperlink_to(crate::i18n::t("Report a problem or suggest an idea"), lamina_engine::links::DISCORD);
    let path = |i: usize| recent.get(i).map_or("", String::as_str);
    match shown.act {
        Some(Act::Open(i)) => app.open_path_in_background(path(i)),
        Some(Act::OpenCopy(i)) => app.open_copy_in_background(path(i)),
        Some(Act::Remove(i)) => app.forget_recent(path(i)),
        Some(Act::Start(i)) => {
            let params = match i.checked_sub(1).and_then(|i| starters.get(i)) {
                Some(starter) => json!({"template": starter.id, "lang": lang_code(lang)}),
                None => json!({}),
            };
            let _ = app.run("file.new", params);
        }
        Some(Act::Templates) => out.page = Some(Page::New),
        None => {}
    }
}

/// New: a blank presentation, then every theme and starter template, with a search box.
pub(super) fn new_page(app: &mut SlideApp, ui: &mut Ui, bs: &mut Backstage) {
    let t = Tokens::get(ui.ctx());
    if tile(ui, "Blank Presentation", None, true).clicked() {
        let _ = app.run("file.new", json!({}));
    }
    ui.add_space(8.0);
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover());
    ui.painter().line_segment([r.left_center(), r.right_center()], Stroke::new(1.0, t.separator));
    ui.add_space(14.0);
    search(ui, &mut bs.query, "Search for themes and templates", 380.0);
    ui.add_space(14.0);
    let q = bs.query.clone();
    let themes = new_tiles(app, ui, &q);
    let templates = if q.trim().is_empty() || !lamina_engine::templates::matching(&q, starter_lang()).is_empty() {
        ui.add_space(18.0);
        heading(ui, "Templates");
        template_tiles(app, ui, &q)
    } else {
        false
    };
    if !themes && !templates {
        dim(ui, &crate::i18n::tf("No themes or templates match “{query}”.", &[("query", &q.trim())]));
    }
}

/// Open: Recent and Browse on the left; the recent presentations (with a search box) on the right.
pub(super) fn open_page(app: &mut SlideApp, ui: &mut Ui, bs: &mut Backstage) {
    let t = Tokens::get(ui.ctx());
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(230.0);
            place_row(ui, Icon::Recent, "Recent", true, 220.0);
            if place_row(ui, Icon::OpenFolder, "Browse", false, 220.0)
                .on_hover_text(crate::i18n::t("Open a presentation from a folder (Ctrl+O)"))
                .clicked()
            {
                let _ = app.run("app.openDialog", json!({}));
            }
            if app.session.recovery_dir.is_some() {
                ui.add_space(24.0);
                if ui.button(crate::i18n::t("Recover Unsaved Presentations")).clicked() {
                    match app.run("file.recovery.open", json!({})) {
                        Ok(v) if v.get("opened").and_then(Value::as_array).is_some_and(|a| a.is_empty()) => {
                            app.set_status("There are no unsaved presentations to recover");
                        }
                        _ => {}
                    }
                }
            }
        });
        let h = ui.available_height().max(320.0);
        let (r, _) = ui.allocate_exact_size(vec2(1.0, h), Sense::hover());
        ui.painter().line_segment([r.center_top(), r.center_bottom()], Stroke::new(1.0, t.separator));
        ui.add_space(24.0);
        ui.vertical(|ui| {
            search(ui, &mut bs.query, "Search for a file", 380.0);
            ui.add_space(12.0);
            heading(ui, "Presentations");
            let q = bs.query.clone();
            recent_list(app, ui, &q);
        });
    });
}
