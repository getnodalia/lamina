//! Task panes on the right: Format Shape, Format Background, Animation, Selection, Comments and
//! Design Ideas.

use egui::{Align2, Color32, CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};
use lamina_model::{AnimClass, AnimStart, Fill, ShapeKind};
use serde_json::{Value, json};

use crate::icons::{self, Icon};
use crate::ribbon::{cref_param, paint_anim_tile};
use crate::theme::{self, Tokens};
use crate::{SlideApp, widgets};

mod animation;
mod background;
mod comments;
mod designer;
mod effect_presets;
mod format_shape;
mod smartart;
mod thesaurus;

use animation::animation;
use background::background;
use comments::{comments, revisions};
use designer::designer;
use format_shape::format_shape;
pub(crate) use format_shape::text_transparency_slider;
#[cfg(test)]
use format_shape::{fill_transparency_to_apply, solid_fill_transparency_percent};
use smartart::smartart;
use thesaurus::thesaurus;

pub fn show(app: &mut SlideApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let Some(pane) = app.ui.pane.clone() else { return };
    egui::Panel::right("task_pane")
        .show_separator_line(false)
        .resizable(true)
        .default_size(app.ui.pane_width)
        .size_range(240.0..=520.0)
        .frame(
            egui::Frame::NONE
                .fill(t.card)
                .corner_radius(crate::theme::ISLAND_RADIUS)
                .inner_margin(egui::Margin::same(12))
                .outer_margin(egui::Margin { left: crate::theme::ISLAND_GAP as i8, ..Default::default() }),
        )
        .show(ui, |ui| {
            app.ui.pane_width = ui.available_width() + 32.0;
            let title = match pane.as_str() {
                "format" => "Format Shape",
                "background" => "Format Background",
                "animation" => "Animation Pane",
                "selection" => "Selection",
                "comments" => "Comments",
                "designer" => "Design Ideas",
                "smartart" => "Text Pane",
                "thesaurus" => "Thesaurus",
                "revisions" => "Revisions",
                _ => "Pane",
            };
            let title = crate::i18n::t(title);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(title).font(theme::bold(16.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (r, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(r, CornerRadius::same(4), t.hover);
                    }
                    icons::paint(ui.painter(), r.shrink(3.0), Icon::Close, t.text_dim, false);
                    if resp.clicked() {
                        app.ui.pane = None;
                    }
                });
            });
            ui.add_space(6.0);
            fill_buttons(ui, t.text_field);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match pane.as_str() {
                "format" => format_shape(app, ui),
                "background" => background(app, ui),
                "animation" => animation(app, ui),
                "selection" => crate::selpane::show(app, ui),
                "comments" => comments(app, ui),
                "designer" => designer(app, ui),
                "smartart" => smartart(app, ui),
                "thesaurus" => thesaurus(app, ui),
                "revisions" => revisions(app, ui),
                _ => {}
            });
        });
}

/// Buttons drawn in `ui` stand on a fill of their own. The ribbon's are bare until the pointer is on
/// them, but in a pane a bare button reads as a line of text.
fn fill_buttons(ui: &mut Ui, fill: Color32) {
    ui.visuals_mut().widgets.inactive.weak_bg_fill = fill;
    ui.spacing_mut().button_padding = vec2(10.0, 4.0);
}

/// The kind of fill or line at the top of a section: a drop-down as wide as the pane, named by its
/// section's title. Returns the kind picked when it is another one.
fn kind_dropdown<'a>(ui: &mut Ui, title: &str, current: &str, kinds: &[(&str, &'a str)]) -> Option<&'a str> {
    let shown = kinds.iter().find(|(_, k)| *k == current).map_or("", |(l, _)| *l);
    let mut picked = None;
    let combo =
        nodalia_ui::ComboBox::from_id_salt(("pane-kind", title)).selected_text(crate::i18n::t(shown)).width(ui.available_width()).show_ui(ui, |ui| {
            for (l, k) in kinds {
                if ui.selectable_label(*k == current, crate::i18n::t(l)).clicked() && *k != current {
                    picked = Some(*k);
                }
            }
        });
    combo.response.widget_info(|| egui::WidgetInfo {
        current_text_value: Some(crate::i18n::t(shown).to_string()),
        ..egui::WidgetInfo::labeled(egui::Role::ComboBox, true, crate::i18n::t(title))
    });
    ui.add_space(4.0);
    picked
}

fn run(app: &mut SlideApp, id: &str, p: Value) {
    let _ = app.run(id, p);
}

fn scheme(app: &SlideApp) -> lamina_color::ColorScheme {
    app.session.active().and_then(|d| d.doc.masters.first().map(|m| m.scheme())).unwrap_or_else(|| lamina_model::Theme::default().colors)
}

fn color_button(
    app: &mut SlideApp,
    ui: &mut Ui,
    label: &str,
    none_label: Option<&str>,
    shown: Option<Color32>,
    on_pick: impl Fn(Option<lamina_model::ColorRef>) -> (String, Value),
) {
    let sc = scheme(app);
    ui.horizontal(|ui| {
        widgets::row_label(ui, label);
        let r = widgets::color_drop_button(ui, "Color", shown);
        widgets::color_popup(&r).show(|ui| {
            if let Some(c) = widgets::color_grid(ui, &sc, none_label) {
                let (id, p) = on_pick(c);
                run(app, &id, p);
            }
        });
    });
}

pub mod animtimeline;
pub mod fillui;
pub mod notes;
pub mod selpane;
#[cfg(test)]
mod smartart_tests;
pub mod thumbs;

#[cfg(test)]
mod background_tests;

#[cfg(test)]
mod effect_presets_tests;

#[cfg(test)]
mod pattern_fill_tests;

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};
    use lamina_color::{ColorTransform, SchemeSlot};
    use lamina_engine::Session;
    use lamina_model::{ColorRef, Fill, ShapeId};
    use serde_json::json;

    /// Every button of a pane has a fill and no outline (Nodalia Design: a thin outline is never a
    /// button's edge).
    #[test]
    fn pane_buttons_have_a_fill_and_no_outline() {
        for (pane, label) in [("selection", "Show All"), ("selection", "Hide All"), ("background", "Reset Background"), ("comments", "+ New Comment")]
        {
            let mut app = SlideApp::new(Session::with_new(), Services::default());
            app.ui.pane = Some(pane.into());
            let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_ui_state(
                |ui, app: &mut SlideApp| {
                    app.logic(ui.ctx());
                    app.ui(ui);
                },
                app,
            );
            h.run_steps(3);
            let button = h.get_by_label(label).rect();
            let mut filled = false;
            for s in &h.output().shapes {
                if let egui::Shape::Rect(r) = &s.shape
                    && r.rect.expand(1.0).contains_rect(button)
                    && button.expand(1.0).contains_rect(r.rect)
                {
                    assert!(r.stroke.is_empty(), "{label} is outlined");
                    filled |= r.fill.a() == 255;
                }
            }
            assert!(filled, "{label} has no fill");
        }
    }

    use super::{fill_transparency_to_apply, solid_fill_transparency_percent};
    use crate::{Services, SlideApp};

    #[test]
    fn solid_fill_transparency_reads_the_alpha_shape_fill_writes() {
        assert_eq!(solid_fill_transparency_percent(None), 0.0);
        assert_eq!(solid_fill_transparency_percent(Some(&Fill::None)), 0.0);
        assert_eq!(solid_fill_transparency_percent(Some(&Fill::Group)), 0.0);
        let plain = Fill::solid(ColorRef::scheme(SchemeSlot::Accent1));
        assert_eq!(solid_fill_transparency_percent(Some(&plain)), 0.0);
        // `shape.fill` transparency 0.4 stores Alpha((1 - 0.4) * 100_000).
        let forty = Fill::solid(ColorRef::scheme(SchemeSlot::Accent1).with(ColorTransform::Alpha(60_000)));
        let p = solid_fill_transparency_percent(Some(&forty));
        assert!((p - 40.0).abs() < 0.01, "{p}");
        let clear = Fill::solid(ColorRef::scheme(SchemeSlot::Accent1).with(ColorTransform::Alpha(0)));
        assert!((solid_fill_transparency_percent(Some(&clear)) - 100.0).abs() < 0.01);
        // A later alpha wins, matching ColorRef::alpha.
        let layered = Fill::solid(ColorRef::scheme(SchemeSlot::Accent1).with(ColorTransform::Alpha(0)).with(ColorTransform::Alpha(60_000)));
        assert!((solid_fill_transparency_percent(Some(&layered)) - 40.0).abs() < 0.01);

        assert_eq!(fill_transparency_to_apply(40.0, 40.0), None);
        assert_eq!(fill_transparency_to_apply(40.005, 40.0), None);
        assert_eq!(fill_transparency_to_apply(f32::NAN, 40.0), None);
        assert_eq!(fill_transparency_to_apply(55.0, 40.0), Some(0.55));
        assert_eq!(fill_transparency_to_apply(0.0, 40.0), Some(0.0));
    }

    fn solid_alpha(app: &SlideApp, id: u32) -> Option<i32> {
        let sh = app.session.active()?.shape(ShapeId(id))?;
        let Fill::Solid { color } = sh.fill.as_ref()? else { return None };
        color.mods.iter().find_map(|m| match m {
            ColorTransform::Alpha(v) => Some(*v),
            _ => None,
        })
    }

    fn slider_values(h: &Harness<'_, SlideApp>) -> Vec<f64> {
        h.query_all_by_role(egui::accesskit::Role::Slider).filter_map(|n| n.accesskit_node().numeric_value()).collect()
    }

    /// The Fill slider shows the selected solid's transparency, and opening the pane
    /// (or looking at another shape first) does not write 0% over it.
    #[test]
    fn fill_transparency_slider_follows_the_selection() {
        let mut s = Session::with_new();
        s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
        let a = s.execute("shape.insert", &json!({"preset": "rect", "rect": [40.0, 40.0, 120.0, 80.0]})).unwrap()["id"].as_u64().unwrap() as u32;
        let b = s.execute("shape.insert", &json!({"preset": "rect", "rect": [200.0, 40.0, 120.0, 80.0]})).unwrap()["id"].as_u64().unwrap() as u32;
        s.execute("shape.fill", &json!({"id": a, "color": "accent1", "transparency": 0.0})).unwrap();
        s.execute("shape.fill", &json!({"id": b, "color": "accent1", "transparency": 0.4})).unwrap();
        s.execute("edit.select", &json!({"ids": [a]})).unwrap();
        let mut app = SlideApp::new(s, Services::default());
        app.ui.pane = Some("format".into());
        app.ui.format_tab = "fill".into();
        let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_ui_state(
            |ui, app: &mut SlideApp| {
                app.logic(ui.ctx());
                app.ui(ui);
            },
            app,
        );
        h.run_steps(3);
        let opaque: Vec<f64> = slider_values(&h);
        assert!(opaque.iter().any(|v| (*v - 0.0).abs() < 0.5), "opaque shape should show 0%, got {opaque:?}");
        assert!(opaque.iter().all(|v| (*v - 40.0).abs() > 0.5), "opaque shape should not show 40%, got {opaque:?}");

        h.state_mut().session.execute("edit.select", &json!({"ids": [b]})).unwrap();
        h.run_steps(3);
        let clear: Vec<f64> = slider_values(&h);
        assert!(clear.iter().any(|v| (*v - 40.0).abs() < 0.5), "40% fill should show 40%, got {clear:?}");
        assert_eq!(solid_alpha(h.state(), b), Some(60_000));

        // 0.37 exposes the slider's numeric entry as a SpinButton with the same name; target the
        // Slider itself so the click lands on the slider, not its text field. A click at its
        // middle is a real edit (50%), not a side effect of opening the pane or selecting b.
        h.get_by_role_and_label(egui::accesskit::Role::Slider, "Transparency").click();
        h.run_steps(2);
        assert_eq!(solid_alpha(h.state(), b), Some(50_000));
        let changed: Vec<f64> = slider_values(&h);
        assert!(changed.iter().any(|v| (*v - 50.0).abs() < 0.5), "the changed slider shows 50%, got {changed:?}");
    }

    /// A blank slide with one selected rectangle, its fill set by `fill` (none for an automatic fill),
    /// in Format Shape ▸ Fill.
    fn fill_pane(fill: Option<serde_json::Value>) -> Harness<'static, SlideApp> {
        let mut s = Session::with_new();
        s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
        let id = s.execute("shape.insert", &json!({"preset": "rect", "rect": [40.0, 40.0, 120.0, 80.0]})).unwrap()["id"].as_u64().unwrap();
        s.execute("edit.select", &json!({"ids": [id]})).unwrap();
        if let Some(p) = fill {
            s.execute("shape.fill", &p).unwrap();
        }
        let mut app = SlideApp::new(s, Services::default());
        app.ui.pane = Some("format".into());
        app.ui.format_tab = "fill".into();
        let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_ui_state(
            |ui, app: &mut SlideApp| {
                app.logic(ui.ctx());
                app.ui(ui);
            },
            app,
        );
        h.run_steps(3);
        h
    }

    fn picture_fill(transparency: f64) -> serde_json::Value {
        let png = lamina_render::Image { width: 2, height: 2, pixels: [255, 0, 0, 255].repeat(4) }.to_png();
        json!({"picture": lamina_engine::cmd::base64_encode(&png), "transparency": transparency})
    }

    /// The "Color" drop buttons in the pane: the fill's, when it shows, and the line's.
    fn color_buttons(h: &Harness<'_, SlideApp>) -> usize {
        h.query_all_by_role(egui::accesskit::Role::Button).filter(|n| n.accesskit_node().label().is_some_and(|l| l.trim() == "Color")).count()
    }

    /// Fill colour and transparency controls appear only for fill kinds they can actually modify.
    #[test]
    fn fill_color_and_transparency_show_only_where_they_change_the_fill() {
        let gradient = json!({"gradient": {"stops": [[0, "accent1"], [1, "accent2"]], "angle": 90}});
        for (name, fill, color, transparency) in [
            ("automatic", None, true, 1),
            ("solid", Some(json!({"color": "accent2"})), true, 1),
            ("no fill", Some(json!({"none": true})), false, 0),
            // The one Transparency row left is the selected gradient stop's.
            ("gradient", Some(gradient), false, 1),
            ("picture", Some(picture_fill(0.0)), false, 1),
        ] {
            let h = fill_pane(fill);
            let fill_color = color_buttons(&h) == 2;
            assert_eq!(fill_color, color, "{name}: fill Color button");
            // 0.37 gives each slider's numeric entry its own SpinButton with the same name, so count
            // the sliders themselves: one per visible Transparency row.
            assert_eq!(
                h.query_all_by_role_and_label(egui::accesskit::Role::Slider, "Transparency").count(),
                transparency,
                "{name}: Transparency rows"
            );
        }
    }

    /// The picture-fill transparency slider reflects and edits the picture fill's own transparency.
    #[test]
    fn picture_fill_transparency_slider_shows_the_picture_transparency() {
        let mut h = fill_pane(Some(picture_fill(0.4)));
        let alpha = |h: &Harness<'_, SlideApp>| {
            let doc = h.state().session.active().unwrap();
            match &doc.selected_shapes()[0].fill {
                Some(Fill::Picture(pf)) => pf.alpha,
                other => panic!("expected a picture fill, got {other:?}"),
            }
        };
        let shown = slider_values(&h);
        assert!(shown.iter().any(|v| (*v - 40.0).abs() < 0.5), "a 40% transparent picture should show 40%, got {shown:?}");
        // 0.37 exposes the slider's numeric entry as a SpinButton with the same name and excludes
        // a label that names another control from label queries, so find the painted label itself:
        // clicking it must leave the picture's transparency alone.
        let label = h
            .get_all_by_role(egui::accesskit::Role::Label)
            .find(|n| n.value().as_deref() == Some("Transparency"))
            .expect("the Transparency label is there");
        label.click();
        h.run_steps(2);
        assert!(alpha(&h).is_some_and(|a| (a - 0.6).abs() < 1e-9), "{:?}", alpha(&h));
    }

    fn kind_box<'h>(h: &'h Harness<'_, SlideApp>, title: &'h str) -> egui_kittest::Node<'h> {
        h.get_by_role_and_label(egui::accesskit::Role::ComboBox, title)
    }

    fn kind_shown(h: &Harness<'_, SlideApp>, title: &str) -> String {
        kind_box(h, title).value().unwrap_or_default()
    }

    fn pick_kind(h: &mut Harness<'_, SlideApp>, title: &str, kind: &str) {
        kind_box(h, title).click();
        h.run_steps(3);
        let option = h.get_all_by_label(kind).find(|n| n.accesskit_node().role() != egui::accesskit::Role::ComboBox);
        option.expect("the kind is in the menu").click();
        h.run_steps(3);
    }

    /// The kinds of fill and line are drop-downs, not a column of round options, and the line's
    /// dash is one of them too.
    #[test]
    fn fill_line_and_dash_are_drop_downs() {
        let mut h = fill_pane(None);
        assert_eq!(h.query_all_by_role(egui::accesskit::Role::RadioButton).count(), 0);
        let line = |h: &Harness<'_, SlideApp>| h.state().session.active().unwrap().selected_shapes()[0].line.clone();
        pick_kind(&mut h, "Line", "Solid line");
        assert_eq!(kind_shown(&h, "Line"), "Solid line");
        pick_kind(&mut h, "Dash type", "Long Dash");
        assert_eq!(line(&h).and_then(|l| l.dash), Some(lamina_model::style::Dash::Preset { name: "lgDash".into() }));
        pick_kind(&mut h, "Line", "No line");
        assert!(matches!(line(&h).and_then(|l| l.fill), Some(Fill::None)));
        // Picking the kind that is already chosen changes nothing.
        let undo = h.state().session.active().unwrap().history.undo.len();
        pick_kind(&mut h, "Line", "No line");
        assert_eq!(h.state().session.active().unwrap().history.undo.len(), undo);
    }

    /// Slide background fill is one of the Fill options. It has no Color button or Transparency
    /// slider of its own.
    #[test]
    fn slide_background_fill_is_a_fill_option() {
        let mut h = fill_pane(None);
        let fill = |h: &Harness<'_, SlideApp>| h.state().session.active().unwrap().selected_shapes()[0].fill.clone();
        let undo = h.state().session.active().unwrap().history.undo.len();
        pick_kind(&mut h, "Fill", "Slide background fill");
        assert_eq!(fill(&h), Some(Fill::Background));
        assert_eq!(h.state().session.active().unwrap().history.undo.len(), undo + 1, "one undo step");
        assert_eq!(kind_shown(&h, "Fill"), "Slide background fill");
        assert_eq!(color_buttons(&h), 1, "only the line's Color button");
        assert_eq!(h.query_all_by_role_and_label(egui::accesskit::Role::Slider, "Transparency").count(), 0);
        // A shape that already has the background fill shows this option chosen, not Automatic.
        let h = fill_pane(Some(json!({"background": true})));
        assert_eq!(kind_shown(&h, "Fill"), "Slide background fill");
        assert_eq!(kind_shown(&h, "Line"), "Automatic");
    }

    /// A picture cannot save a slide background fill, so its Fill options leave it out. A group
    /// that holds a shape keeps the option.
    #[test]
    fn a_picture_has_no_slide_background_fill_option() {
        let pane = |group: bool| {
            let mut s = Session::with_new();
            s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
            let png = lamina_render::Image { width: 2, height: 2, pixels: [255, 0, 0, 255].repeat(4) }.to_png();
            let pic =
                s.execute("insert.picture", &json!({"data": lamina_engine::cmd::base64_encode(&png), "name": "red.png"})).unwrap()["id"].clone();
            if group {
                let shape = s.execute("shape.insert", &json!({"preset": "rect", "rect": [500.0, 40.0, 120.0, 80.0]})).unwrap()["id"].clone();
                s.execute("edit.select", &json!({"ids": [pic, shape]})).unwrap();
                s.execute("arrange.group", &json!({})).unwrap();
                s.execute("shape.fill", &json!({"color": "#ff0000"})).unwrap();
            }
            let mut app = SlideApp::new(s, Services::default());
            app.ui.pane = Some("format".into());
            app.ui.format_tab = "fill".into();
            let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_ui_state(
                |ui, app: &mut SlideApp| {
                    app.logic(ui.ctx());
                    app.ui(ui);
                },
                app,
            );
            h.run_steps(3);
            h
        };
        let mut h = pane(false);
        kind_box(&h, "Fill").click();
        h.run_steps(3);
        assert!(h.query_by_label("Pattern fill").is_some(), "the Fill options are shown");
        assert!(h.query_by_label("Slide background fill").is_none());
        let mut h = pane(true);
        pick_kind(&mut h, "Fill", "Slide background fill");
        let st = h.state().session.active().unwrap();
        let group = st.selected_shapes()[0];
        let fills: Vec<_> = group.children().iter().map(|m| m.fill.clone()).collect();
        assert_eq!(fills[1], Some(Fill::Background), "the group's shape takes the fill");
        assert!(matches!(fills[0], Some(Fill::Solid { .. })), "the picture keeps its fill: {:?}", fills[0]);
        assert_eq!(group.fill, None, "the group's own fill is cleared");
        assert_eq!(kind_shown(&h, "Fill"), "Slide background fill");
        assert_eq!(h.query_all_by_role_and_label(egui::accesskit::Role::Slider, "Transparency").count(), 0);
        assert_eq!(color_buttons(&h), 1, "only the line's Color button");
    }

    /// A group whose picture uses the group's fill keeps that fill, and still shows Slide
    /// background fill chosen once its shapes have it.
    #[test]
    fn a_group_that_keeps_its_fill_shows_slide_background_fill() {
        let mut s = Session::with_new();
        s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
        let png = lamina_render::Image { width: 2, height: 2, pixels: [0, 0, 0, 0].repeat(4) }.to_png();
        let pic = s.execute("insert.picture", &json!({"data": lamina_engine::cmd::base64_encode(&png), "name": "clear.png"})).unwrap()["id"]
            .as_u64()
            .unwrap();
        let shape = s.execute("shape.insert", &json!({"preset": "rect", "rect": [500.0, 40.0, 120.0, 80.0]})).unwrap()["id"].as_u64().unwrap();
        s.execute("edit.select", &json!({"ids": [pic, shape]})).unwrap();
        s.execute("arrange.group", &json!({})).unwrap();
        s.execute("shape.fill", &json!({"gradient": {"stops": [[0, "#ff0000"], [1, "#0000ff"]]}})).unwrap();
        s.edit(|doc, _| {
            for slide in &mut doc.slides {
                let slide = std::sync::Arc::make_mut(slide);
                if let Some(p) = slide.shape_mut(ShapeId(pic as u32)) {
                    p.fill = Some(Fill::Group);
                }
            }
            Ok(())
        })
        .unwrap();
        let mut app = SlideApp::new(s, Services::default());
        app.ui.pane = Some("format".into());
        app.ui.format_tab = "fill".into();
        let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_ui_state(
            |ui, app: &mut SlideApp| {
                app.logic(ui.ctx());
                app.ui(ui);
            },
            app,
        );
        h.run_steps(3);
        pick_kind(&mut h, "Fill", "Slide background fill");
        let st = h.state().session.active().unwrap();
        assert!(matches!(st.selected_shapes()[0].fill, Some(Fill::Gradient(_))), "the group keeps the fill its picture uses");
        assert_eq!(st.shape(ShapeId(shape as u32)).unwrap().fill, Some(Fill::Background));
        assert_eq!(kind_shown(&h, "Fill"), "Slide background fill");
        assert!(h.query_by_label("Rotate with shape").is_none(), "no editor for the group's kept gradient");
        assert_eq!(h.query_all_by_role_and_label(egui::accesskit::Role::Slider, "Transparency").count(), 0);
        assert_eq!(color_buttons(&h), 1, "only the line's Color button");
    }
}

#[cfg(test)]
mod thesaurus_tests;
