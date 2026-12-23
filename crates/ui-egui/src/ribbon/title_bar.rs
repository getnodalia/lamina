use super::{Align2, Icon, Rect, Sense, SlideApp, Tokens, Ui, json, pos2, theme, vec2};
use crate::widgets::ndl_icon_button;
use nodalia_theme::titlebar::{self, Placement};

/// The title bar's height where Lámina draws the whole window frame (Linux, the BSDs, Windows):
/// room for Nodalia's 28 pt window controls with a margin above and below.
pub const TITLE_H: f32 = 44.0;

/// macOS draws the window into the title bar (`with_fullsize_content_view`) and AppKit paints the
/// traffic lights itself, 16 pt from the top of the window on macOS 27. Moving them would take
/// AppKit calls (`unsafe`, forbidden here), so on macOS the title bar is the band they are centred
/// in, with the controls beside them (#71). Up to macOS 15 the lights are smaller and centred 14 pt
/// from the top, about 2 pt above this bar's centre.
pub const MAC_TITLE_BAR: f32 = 32.0;

/// The traffic lights as AppKit lays them out, measured on macOS 27: button diameter,
/// centre-to-centre pitch and the first button's left edge.
#[cfg(test)]
pub(super) const MAC_LIGHT: f32 = 14.0;

#[cfg(test)]
pub(super) const MAC_LIGHT_PITCH: f32 = 23.0;

#[cfg(test)]
pub(super) const MAC_LIGHTS_LEFT: f32 = 9.0;

/// Where title-bar content starts on macOS: the end of the three lights plus the gap the lights
/// keep from the top of the window.
pub const MAC_CONTENT_LEFT: f32 = nodalia_theme::titlebar::MAC_LIGHTS;

/// The title bar's height, the left edge of its content and the height of its tallest control.
/// With the integrated title bar (macOS) the bar is shorter, so the controls shrink to keep a
/// margin above and below them.
pub(super) fn title_geometry(integrated: bool) -> (f32, f32, f32) {
    if integrated { (MAC_TITLE_BAR, MAC_CONTENT_LEFT, 22.0) } else { (TITLE_H, theme::ISLAND_GAP + 2.0, 30.0) }
}

/// The window's title row: the app menu and quick access, the centred title, then search, the
/// comments pane, Present and (Linux, unless the desktop's are preferred) Nodalia's window
/// controls.
pub fn title_bar(app: &mut SlideApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let (height, left, control_h) = title_geometry(app.integrated_titlebar);
    egui::Panel::top("title_bar").show_separator_line(false).exact_size(height).frame(egui::Frame::NONE.fill(t.chrome)).show(ui, |ui| {
        let rect = ui.max_rect();
        // Dragging the empty title bar moves the window.
        let drag = ui.interact(rect, ui.scope_id().with("titledrag"), Sense::click_and_drag());
        // The drag surface is not a button: a full-width Button would be announced as one.
        drag.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Window, true, crate::i18n::t("Window title bar")));
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            let max = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
        }
        // Where the window buttons are decides which end of the bar they take (Linux: the
        // desktop's side) and how much room the content leaves them.
        let placement = if app.draws_window_controls() { Placement::nodalia(titlebar::system_side()) } else { Placement::system() };
        let mut insets = placement.insets(false);
        if nodalia_caption::WANTED && app.draws_window_controls() {
            insets.right = nodalia_caption::WIDTH + titlebar::CONTENT_GAP;
        }
        let left = left + insets.left;
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_max(pos2(rect.min.x + left, rect.min.y), pos2(rect.min.x + left + 460.0, rect.max.y)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        child.spacing_mut().item_spacing.x = 2.0;
        app_menu(app, &mut child, control_h);
        child.add_space(6.0);
        let has_doc = app.session.active().is_some();
        let dirty = app.session.active().is_some_and(|d| d.is_dirty());
        crate::qat::show(app, &mut child);
        let title = app
            .session
            .active()
            .map(|d| format!("{}{}", d.title(), if dirty { crate::i18n::t(" — Edited") } else { "" }))
            .unwrap_or_else(|| "Lámina".into());
        let left_end = child.min_rect().max.x;
        // Right side.
        let mut right_edge = rect.max.x - theme::ISLAND_GAP - 2.0;
        if app.draws_window_controls() {
            window_controls(ui, rect, placement);
            right_edge = rect.max.x - theme::ISLAND_GAP - 2.0 - insets.right;
        }
        let mut right = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_max(pos2(right_edge - 360.0, rect.min.y), pos2(right_edge, rect.max.y)))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        right.spacing_mut().item_spacing.x = 6.0;
        let present = right.add(
            egui::Button::new(egui::RichText::new(crate::i18n::t("Present")).color(t.accent_text).font(theme::bold(13.0)))
                .fill(t.accent)
                .corner_radius(control_h / 2.0)
                .min_size(vec2(92.0, control_h)),
        );
        if present.clicked() && has_doc {
            let from = app.session.active().map(|d| d.selection.slide).unwrap_or(0);
            app.start_show(from, false);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if crate::assistant::offered(app, right.ctx()) {
            crate::assistant::button(app, &mut right, control_h);
        }
        if crate::widgets::plain_icon_toggle(&mut right, Icon::CommentsBubble, "Comments", has_doc, app.ui.pane.as_deref() == Some("comments"))
            .clicked()
        {
            let _ = app.run("view.pane", json!({"pane": "comments", "toggle": true}));
        }
        if search_field(&mut right, control_h).clicked() {
            app.palette = Some((String::new(), 0));
        }
        // The title is centred, but never runs into the menu on its left or the search field on
        // its right: a long name is shortened with an ellipsis instead.
        paint_title(ui, rect, left_end, right.min_rect().min.x, &title, t.text);
    });
}

/// Space kept between the title and the controls on either side of it.
const TITLE_GAP: f32 = 16.0;

/// Left edge of a title `width` wide: centred on `center` unless that would bring it within
/// `TITLE_GAP` of the controls that end at `left` or start at `right`.
fn title_x(center: f32, width: f32, left: f32, right: f32) -> f32 {
    let min = left + TITLE_GAP;
    (center - width / 2.0).clamp(min, (right - TITLE_GAP - width).max(min))
}

/// Draws `title` centred in the bar, shortened with an ellipsis so that it stays between `left`
/// and `right` (the edges of the controls on each side) with `TITLE_GAP` to spare.
fn paint_title(ui: &Ui, bar: Rect, left: f32, right: f32, title: &str, color: egui::Color32) {
    let room = (right - left - 2.0 * TITLE_GAP).max(0.0);
    let mut job = egui::text::LayoutJob::simple_singleline(title.to_owned(), theme::bold(13.0), color);
    job.wrap = egui::text::TextWrapping { max_width: room, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    let galley = ui.painter().layout_job(job);
    let x = title_x(bar.center().x, galley.size().x, left, right);
    ui.painter().galley(pos2(x, bar.center().y - galley.size().y / 2.0), galley, color);
}

/// The app menu (the "hamburger"), the same in every Nodalia office app: Preferences, Keyboard
/// shortcuts, Check for updates, About and Quit. Everything else lives in the ribbon.
fn app_menu(app: &mut SlideApp, ui: &mut Ui, size: f32) {
    let open = egui::Popup::is_id_open(ui.ctx(), ui.make_persistent_id("app_menu_popup"));
    let r = ndl_icon_button(ui, "menu", "Main menu", size, open);
    let mut run = None;
    egui::Popup::menu(&r).id(ui.make_persistent_id("app_menu_popup")).width(APP_MENU_WIDTH).show(|ui| {
        for (label, icon, cmd) in APP_MENU {
            if *label == "-" {
                ui.separator();
            } else if app_menu_item(ui, icon, label).clicked() {
                run = Some(*cmd);
                ui.close();
            }
        }
    });
    match run {
        // Quitting closes the window, which asks about unsaved presentations first.
        Some("quit") => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
        Some(cmd) => {
            let _ = app.run(cmd, json!({}));
        }
        None => {}
    }
}

const APP_MENU_WIDTH: f32 = 228.0;

/// One row of the app menu: a bold NDL icon, 8 pt of space, then the label.
fn app_menu_item(ui: &mut Ui, icon: &str, label: &str) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let width = ui.available_width().max(APP_MENU_WIDTH - 16.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::MenuItem, true, label));
    if resp.hovered() {
        ui.painter().rect_filled(rect, 6.0, t.hover);
    }
    let glyph = Rect::from_center_size(pos2(rect.min.x + 18.0, rect.center().y), vec2(16.0, 16.0));
    if let Some(icon) = nodalia_theme::icons::get(icon) {
        nodalia_theme::icons::paint(ui.painter(), glyph, icon, nodalia_theme::icons::Style::bold(t.text));
    }
    ui.painter().text(pos2(glyph.max.x + 8.0, rect.center().y), Align2::LEFT_CENTER, label, theme::font(13.5), t.text);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The app menu's entries in order: label, icon, command ("-" is a separator, "quit" closes the
/// window).
pub const APP_MENU: &[(&str, &str, &str)] = &[
    ("Preferences", "settings", "app.preferences"),
    ("Keyboard shortcuts", "keyboard", "app.shortcuts"),
    ("Check for updates…", "refresh", "app.checkUpdates"),
    ("About Lámina", "info", "app.about"),
    ("-", "", ""),
    ("Quit", "log-out", "quit"),
];

/// The command search, drawn as a rounded field: a click opens the command palette.
fn search_field(ui: &mut Ui, height: f32) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(240.0, height), Sense::click());
    let fill = if resp.hovered() { t.hover } else { t.text_field };
    ui.painter().rect_filled(rect, height / 2.0, fill);
    if let Some(icon) = nodalia_theme::icons::get("search") {
        let glyph = Rect::from_center_size(pos2(rect.min.x + height / 2.0 + 2.0, rect.center().y), vec2(16.0, 16.0));
        nodalia_theme::icons::paint(ui.painter(), glyph, icon, nodalia_theme::icons::Style::bold(t.text_dim));
    }
    let hint = crate::i18n::t(if cfg!(target_os = "macos") { "Search commands  ⇧⌘P" } else { "Search commands  Ctrl+Shift+P" });
    ui.painter().text(pos2(rect.min.x + height + 6.0, rect.center().y), Align2::LEFT_CENTER, hint, theme::font(12.5), t.text_faint);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::t("Search commands")));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The minimize, maximize (or restore) and close buttons in `bar`: Nodalia's, or Windows' own style.
fn window_controls(ui: &Ui, bar: Rect, placement: Placement) {
    if nodalia_caption::WANTED {
        let labels = nodalia_caption::Labels {
            minimize: crate::i18n::t("Minimize"),
            maximize: crate::i18n::t("Maximize"),
            restore: crate::i18n::t("Restore"),
            close: crate::i18n::t("Close"),
        };
        if let Some(command) = nodalia_caption::show(ui, bar, labels) {
            ui.ctx().send_viewport_cmd(command);
        }
        return;
    }
    let dark = Tokens::get(ui.ctx()).dark;
    let mode = if dark { nodalia_theme::Mode::Dark } else { nodalia_theme::Mode::Light };
    let (focused, maximized) = ui.input(|i| (i.viewport().focused.unwrap_or(true), i.viewport().maximized.unwrap_or(false)));
    let labels = nodalia_theme::window_controls::Labels { minimize: "Minimize", maximize: "Maximize", restore: "Restore", close: "Close" };
    let action = nodalia_theme::window_controls::show_on(
        ui,
        placement.controls_rect(bar),
        placement.side,
        &theme::palette(dark),
        mode,
        focused,
        maximized,
        labels,
    );
    use nodalia_theme::window_controls::Action;
    let cmd = match action {
        Some(Action::Minimize) => egui::ViewportCommand::Minimized(true),
        Some(Action::Maximize) => egui::ViewportCommand::Maximized(true),
        Some(Action::Restore) => egui::ViewportCommand::Maximized(false),
        Some(Action::Close) => egui::ViewportCommand::Close,
        None => return,
    };
    ui.ctx().send_viewport_cmd(cmd);
}

#[cfg(test)]
mod title_tests {
    use super::*;

    #[test]
    fn a_title_stays_clear_of_the_controls_on_both_sides() {
        // Room to spare: centred.
        assert_eq!(title_x(500.0, 100.0, 100.0, 900.0), 450.0);
        // A wide title pushed right by the menu, and left by the search field.
        assert_eq!(title_x(300.0, 400.0, 250.0, 900.0), 250.0 + TITLE_GAP);
        assert_eq!(title_x(800.0, 300.0, 100.0, 900.0), 900.0 - TITLE_GAP - 300.0);
        // No room at all never goes left of the menu.
        assert_eq!(title_x(500.0, 300.0, 400.0, 500.0), 400.0 + TITLE_GAP);
    }
}
