use lamina_model::{Chart, ShapeKind};

use super::arrange::arrange_group;
use super::insert::chart_menu_types;
use super::{Icon, ShapeId, SlideApp, Ui, big, big_button, group, json};

fn selected_chart(app: &SlideApp) -> Option<(Chart, ShapeId)> {
    let st = app.session.active()?;
    st.selected_shapes().into_iter().find_map(|x| if let ShapeKind::Chart(c) = &x.kind { Some(((**c).clone(), x.id)) } else { None })
}

/// One switch in the Add Chart Element menu: shows `on`, and applies `change` when clicked.
fn element(app: &mut SlideApp, ui: &mut Ui, id: ShapeId, label: &str, on: bool, change: serde_json::Value) {
    if ui.selectable_label(on, crate::i18n::t(label)).clicked() {
        let mut p = change;
        p["id"] = json!(id.0);
        let _ = app.run("chart.options", p);
        ui.close();
    }
}

/// Chart Design › Add Chart Element: switch the chart's title, axis titles, data labels, gridlines
/// and legend.
fn elements_menu(app: &mut SlideApp, ui: &mut Ui) {
    let Some((c, id)) = selected_chart(app) else { return };
    let new_title = |label: &str, on: bool| if on { serde_json::Value::Null } else { json!(crate::i18n::t(label)) };
    let title = c.title.is_some();
    element(app, ui, id, "Chart Title", title, json!({"title": new_title("Chart Title", title)}));
    element(app, ui, id, "Data Labels", c.data_labels, json!({"dataLabels": !c.data_labels}));
    if c.kind.has_axes() {
        ui.menu_button(crate::i18n::t("Axis Titles"), |ui| {
            // A bar chart's categories run up the side.
            let mut axes = [("category", c.axis_titles.0.is_some()), ("value", c.axis_titles.1.is_some())];
            if c.kind.horizontal() {
                axes.reverse();
            }
            for (label, (axis, on)) in ["Primary Horizontal", "Primary Vertical"].into_iter().zip(axes) {
                element(app, ui, id, label, on, json!({"axisTitles": {axis: new_title("Axis Title", on)}}));
            }
        });
        ui.menu_button(crate::i18n::t("Gridlines"), |ui| {
            element(app, ui, id, "Major", c.gridlines, json!({"gridlines": !c.gridlines}));
            element(app, ui, id, "Minor", c.minor_gridlines, json!({"minorGridlines": !c.minor_gridlines}));
        });
    }
    ui.menu_button(crate::i18n::t("Legend"), |ui| {
        element(app, ui, id, "None", c.legend.is_none(), json!({"legend": null}));
        for (label, at) in [("Right", "r"), ("Top", "t"), ("Left", "l"), ("Bottom", "b")] {
            element(app, ui, id, label, c.legend.as_deref() == Some(at), json!({"legend": at}));
        }
    });
}

pub(super) fn chart_design(app: &mut SlideApp, ui: &mut Ui) {
    group(ui, |ui| {
        let r = big_button(ui, Icon::ChartElements, "Add Chart\nElement", true);
        egui::Popup::menu(&r).show(|ui| elements_menu(app, ui));
    });
    group(ui, |ui| {
        let r = big_button(ui, Icon::ChangeChartType, "Change\nChart Type", true);
        egui::Popup::menu(&r).show(|ui| {
            for k in chart_menu_types() {
                let Some(k) = k else {
                    ui.separator();
                    continue;
                };
                if ui.button(crate::i18n::t(k.label())).clicked() {
                    // Replace the chart's type keeping its data.
                    if let Some(id) = app.session.active().and_then(|d| d.selection.shapes.first().copied()) {
                        let _ = app.run("chart.type", json!({"id": id.0, "type": format!("{k:?}")}));
                    }
                }
            }
        });
        big(app, ui, Icon::EditData, "Edit\nData", "app.dialog", json!({"id": "chartData"}));
        big(app, ui, Icon::UpdateSource, "Update from\nSource", "chart.refreshFromSource", json!({}));
    });
    arrange_group(app, ui);
}
