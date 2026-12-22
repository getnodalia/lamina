use super::{
    Align2, Color32, CornerRadius, Icon, Rect, Sense, SlideApp, Stroke, Tokens, Ui, big, big_button, enabled, group, json, pos2, run, scheme,
    small_button, theme, vec2, widgets,
};

// ---------- Design ----------

/// Render the Design tab's themes, variants, colours, fonts, effects, background, and slide
/// size controls.
pub(super) fn design(app: &mut SlideApp, ui: &mut Ui) {
    let themes = lamina_model::theme::builtin_themes();
    let cur = app.session.active().and_then(|d| d.doc.masters.first().map(|m| m.theme.name.clone())).unwrap_or_default();
    group(ui, |ui| {
        let sel = themes.iter().position(|th| th.name == cur);
        let names: Vec<String> = themes.iter().map(|t| t.name.clone()).collect();
        // The strip shows a handful; the arrow opens every design with its name.
        const SHOWN: usize = 5;
        let mut pick = None;
        if let Some(i) = widgets::gallery(
            ui,
            themes.len().min(SHOWN),
            vec2(84.0, 56.0),
            sel,
            |p, r, i| {
                if let Some(th) = themes.get(i) {
                    paint_theme_tile(p, r, th);
                }
            },
            |i| names.get(i).map(|n| crate::i18n::t(n).to_string()).unwrap_or_default(),
        ) {
            pick = Some(i);
        }
        let more = widgets::drop_button(ui, "", vec2(14.0, 52.0), true);
        more.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::t("All themes")));
        egui::Popup::menu(&more).width(6.0 * 100.0 + 20.0).show(|ui| {
            egui::Grid::new("all_themes").spacing(vec2(8.0, 6.0)).show(ui, |ui| {
                for (i, th) in themes.iter().enumerate() {
                    ui.vertical(|ui| {
                        let (rect, resp) = ui.allocate_exact_size(vec2(92.0, 62.0), Sense::click());
                        let t = Tokens::get(ui.ctx());
                        if sel == Some(i) || resp.hovered() {
                            ui.painter().rect_filled(rect.expand(1.0), CornerRadius::same(4), if sel == Some(i) { t.selected } else { t.hover });
                        }
                        paint_theme_tile(ui.painter(), rect.shrink(3.0), th);
                        let name = crate::i18n::t(&th.name).to_string();
                        ui.add_sized(vec2(92.0, 14.0), egui::Label::new(egui::RichText::new(name).font(theme::font(11.0))).truncate());
                        if resp.clicked() {
                            pick = Some(i);
                            ui.close();
                        }
                    });
                    if (i + 1) % 6 == 0 {
                        ui.end_row();
                    }
                }
            });
        });
        if let Some(n) = pick.and_then(|i| names.get(i)) {
            run(app, "design.theme", json!({"name": n}));
        }
        if small_button(ui, Icon::OpenFolder, "Browse for Themes…", enabled(app, "design.browseTheme"), false).clicked() {
            run(app, "app.browseThemeDialog", json!({}));
        }
    });
    // Variants: the current theme in its four colour variations.
    if let Some(th) = app.session.active().and_then(|d| d.doc.masters.first().map(|m| m.theme.clone())) {
        let variants = lamina_model::theme::theme_variants(&th);
        let tiles: Vec<lamina_model::Theme> = variants.iter().map(|c| lamina_model::Theme { colors: c.clone(), ..th.clone() }).collect();
        let names: Vec<String> = variants.iter().map(|c| c.name.clone()).collect();
        let sel = variants.iter().position(|c| c.colors == th.colors.colors);
        group(ui, |ui| {
            if let Some(i) = widgets::gallery(
                ui,
                tiles.len(),
                vec2(84.0, 56.0),
                sel,
                |p, r, i| {
                    if let Some(t) = tiles.get(i) {
                        paint_theme_tile(p, r, t);
                    }
                },
                |i| names.get(i).map(|n| crate::i18n::t(n).to_string()).unwrap_or_default(),
            ) {
                run(app, "design.variant", json!({"index": i}));
            }
        });
    }
    group(ui, |ui| {
        let r = big_button(ui, Icon::Colors, "Colors", true);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::t("Colors")));
        egui::Popup::menu(&r).width(240.0).show(|ui| {
            for cs in lamina_model::theme::builtin_color_schemes() {
                ui.horizontal(|ui| {
                    let (rect, resp) = ui.allocate_exact_size(vec2(220.0, 20.0), Sense::click());
                    let p = ui.painter();
                    for (k, c) in cs.colors.iter().take(10).skip(2).enumerate() {
                        p.rect_filled(
                            Rect::from_min_size(rect.min + vec2(k as f32 * 12.0, 3.0), vec2(11.0, 14.0)),
                            CornerRadius::ZERO,
                            theme::to_color32(*c),
                        );
                    }
                    p.text(
                        rect.min + vec2(104.0, 10.0),
                        Align2::LEFT_CENTER,
                        crate::i18n::t(&cs.name),
                        theme::font(12.0),
                        Tokens::get(ui.ctx()).text,
                    );
                    if resp.clicked() {
                        run(app, "design.colors", json!({"name": cs.name}));
                        ui.close();
                    }
                });
            }
            ui.separator();
            if ui.button(crate::i18n::t("Customize Colors…")).clicked() {
                run(app, "design.colors", json!({}));
                ui.close();
            }
        });
        let r = big_button(ui, Icon::Fonts, "Fonts", true);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::t("Fonts")));
        egui::Popup::menu(&r).width(220.0).show(|ui| {
            for fs in lamina_model::theme::builtin_font_schemes() {
                if ui.button(format!("{}\n   {} / {}", crate::i18n::t(&fs.name), fs.major.latin, fs.minor.latin)).clicked() {
                    run(app, "design.fonts", json!({"name": fs.name}));
                }
            }
            ui.separator();
            if ui.button(crate::i18n::t("Customize Fonts…")).clicked() {
                run(app, "design.fonts", json!({}));
                ui.close();
            }
        });
        let r = big_button(ui, Icon::ShapeEffects, "Effects", true);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::t("Effects")));
        egui::Popup::menu(&r).width(180.0).show(|ui| {
            for fs in lamina_model::theme::builtin_format_schemes() {
                if ui.button(crate::i18n::t(&fs.name)).clicked() {
                    run(app, "design.effects", json!({"name": fs.name}));
                    ui.close();
                }
            }
        });
        let r = big_button(ui, Icon::BackgroundStyles, "Background\nStyles", true);
        egui::Popup::menu(&r).show(|ui| {
            egui::Grid::new("bgstyles").show(ui, |ui| {
                let sc = scheme(app);
                for i in 1..=12 {
                    let slots =
                        [lamina_color::SchemeSlot::Lt1, lamina_color::SchemeSlot::Lt2, lamina_color::SchemeSlot::Dk2, lamina_color::SchemeSlot::Dk1];
                    let base = theme::to_color32(sc.get(slots[(i - 1) % 4]));
                    let shade = match (i - 1) / 4 {
                        0 => base,
                        1 => base.lerp_to_gamma(Color32::GRAY, 0.15),
                        _ => base.lerp_to_gamma(Color32::BLACK, 0.12),
                    };
                    let (rect, resp) = ui.allocate_exact_size(vec2(48.0, 28.0), Sense::click());
                    ui.painter().rect(rect, CornerRadius::same(2), shade, Stroke::new(1.0, Tokens::get(ui.ctx()).border), egui::StrokeKind::Inside);
                    if resp.on_hover_text(crate::i18n::tf("Style {n}", &[("n", &i)])).clicked() {
                        run(app, "design.background", json!({"style": i, "all": true}));
                        ui.close();
                    }
                    if i % 4 == 0 {
                        ui.end_row();
                    }
                }
            });
            if ui.button(crate::i18n::t("Reset Slide Background")).clicked() {
                run(app, "design.background", json!({"reset": true}));
            }
        });
    });
    group(ui, |ui| {
        let r = big_button(ui, Icon::SlideSize, "Slide\nSize", true);
        egui::Popup::menu(&r).show(|ui| {
            if ui.button(crate::i18n::t("Standard (4:3)")).clicked() {
                run(app, "design.slideSize", json!({"preset": "standard"}));
            }
            if ui.button(crate::i18n::t("Widescreen (16:9)")).clicked() {
                run(app, "design.slideSize", json!({"preset": "widescreen"}));
            }
            if ui.button(crate::i18n::t("Page Setup…")).clicked() {
                app.dialog = Some(crate::dialogs::Dialog::new("slideSize"));
            }
        });
        big(app, ui, Icon::FormatBackground, "Format\nBackground", "view.pane", json!({"pane": "background"}));
    });
    group(ui, |ui| {
        big(app, ui, Icon::DesignIdeas, "Design\nIdeas", "view.pane", json!({"pane": "designer"}));
    });
}

pub fn paint_theme_tile(p: &egui::Painter, r: Rect, th: &lamina_model::Theme) {
    if let Some(pv) = lamina_model::designs::preview(th) {
        paint_design_tile(p, r, &pv);
        return;
    }
    let bg = theme::to_color32(th.colors.get(lamina_color::SchemeSlot::Lt1));
    let fg = theme::to_color32(th.colors.get(lamina_color::SchemeSlot::Dk1));
    p.rect(r, CornerRadius::same(2), bg, Stroke::new(1.0, Color32::from_gray(200)), egui::StrokeKind::Inside);
    p.text(r.min + vec2(8.0, r.height() * 0.42), Align2::LEFT_CENTER, "Aa", theme::font(r.height() * 0.38), fg);
    let w = (r.width() - 16.0) / 6.0;
    for k in 0..6 {
        let c = theme::to_color32(th.colors.colors.get(4 + k).copied().unwrap_or(lamina_color::Rgba::BLACK));
        p.rect_filled(Rect::from_min_size(pos2(r.min.x + 8.0 + k as f32 * w, r.max.y - 11.0), vec2(w - 1.5, 5.0)), CornerRadius::ZERO, c);
    }
}

/// A design's title slide in miniature: its background, artwork and a title sample.
fn paint_design_tile(p: &egui::Painter, r: Rect, pv: &lamina_model::designs::Preview) {
    use lamina_model::text::Align;
    let slide = |f: [f64; 4]| {
        Rect::from_min_size(
            pos2(r.min.x + f[0] as f32 * r.width(), r.min.y + f[1] as f32 * r.height()),
            vec2(f[2] as f32 * r.width(), f[3] as f32 * r.height()),
        )
    };
    p.rect_filled(r, CornerRadius::same(2), theme::to_color32(pv.background));
    let clipped = p.with_clip_rect(r);
    for sh in &pv.shapes {
        let b = slide(sh.rect);
        let c = theme::to_color32(sh.color);
        let corner = |hx: bool, vy: bool| pos2(if hx { b.max.x } else { b.min.x }, if vy { b.max.y } else { b.min.y });
        match sh.preset {
            "ellipse" | "pie" | "donut" | "teardrop" | "hexagon" => {
                let radius = b.width().min(b.height()) / 2.0;
                if sh.outline {
                    clipped.circle_stroke(b.center(), radius, Stroke::new(0.8, c));
                } else {
                    clipped.circle_filled(b.center(), radius, c);
                }
            }
            "rtTriangle" => {
                // Right angle at the bottom left, mirrored by the flips.
                let pts = vec![corner(sh.flip_h, sh.flip_v), corner(!sh.flip_h, sh.flip_v), corner(sh.flip_h, !sh.flip_v)];
                clipped.add(egui::Shape::convex_polygon(pts, c, Stroke::NONE));
            }
            "triangle" => {
                let pts = vec![pos2(b.center().x, b.min.y), b.right_bottom(), b.left_bottom()];
                clipped.add(egui::Shape::convex_polygon(pts, c, Stroke::NONE));
            }
            "diamond" => {
                let pts = vec![b.center_top(), b.right_center(), b.center_bottom(), b.left_center()];
                clipped.add(egui::Shape::convex_polygon(pts, c, Stroke::NONE));
            }
            "roundRect" => {
                clipped.rect_filled(b, CornerRadius::same((b.height() / 2.0).min(255.0) as u8), c);
            }
            _ => {
                if b.width().min(b.height()) < 0.9 {
                    // Hairlines stay visible at tile size.
                    let line = if b.width() < b.height() {
                        Rect::from_min_size(b.min, vec2(0.6, b.height()))
                    } else {
                        Rect::from_min_size(b.min, vec2(b.width(), 0.6))
                    };
                    clipped.rect_filled(line, CornerRadius::ZERO, c);
                } else {
                    clipped.rect_filled(b, CornerRadius::ZERO, c);
                }
            }
        }
    }
    let t = slide(pv.title);
    let fg = theme::to_color32(pv.text);
    let (anchor, x) = match pv.align {
        Align::Center => (Align2::CENTER_CENTER, t.center().x),
        _ => (Align2::LEFT_CENTER, t.min.x + 2.0),
    };
    clipped.text(pos2(x, t.center().y + t.height() * 0.2), anchor, "Aa", theme::bold(r.height() * 0.34), fg);
    p.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.0, Color32::from_gray(200)), egui::StrokeKind::Inside);
}
