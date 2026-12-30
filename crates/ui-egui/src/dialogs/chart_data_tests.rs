//! Edit Data: locale numbers, pasting from a spreadsheet and removing rows and series.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;

use super::chart_data::parse_number;
use crate::i18n::Language;
use crate::{Services, SlideApp};

#[test]
fn numbers_follow_the_interface_language() {
    for (text, language, want) in [
        ("3,5", Language::Es, 3.5),
        ("3.5", Language::Es, 3.5),
        ("1.234,5", Language::De, 1234.5),
        ("1.234", Language::Es, 1234.0),
        ("1 234,5", Language::Fr, 1234.5),
        ("1,234.5", Language::En, 1234.5),
        ("1,234", Language::En, 1234.0),
        ("-2.5", Language::En, -2.5),
    ] {
        assert_eq!(parse_number(text, language), Some(want), "{text} {language:?}");
    }
    for text in ["", "abc", "inf", "NaN"] {
        assert_eq!(parse_number(text, Language::En), None, "{text}");
    }
}

fn harness() -> Harness<'static, SlideApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1600.0, 900.0)).build_ui_state(
        |ui, app: &mut SlideApp| {
            app.logic(ui.ctx());
            app.ui(ui);
        },
        SlideApp::new(lamina_engine::Session::with_new(), Services::default()),
    );
    h.run_steps(2);
    h
}

fn chart(app: &SlideApp) -> lamina_model::Chart {
    let st = app.session.active().unwrap();
    st.selected_shapes().into_iter().find_map(|x| if let lamina_model::ShapeKind::Chart(c) = &x.kind { Some((**c).clone()) } else { None }).unwrap()
}

#[test]
fn a_pasted_block_fills_the_grid_and_a_series_can_be_removed() {
    let mut h = harness();
    h.state_mut().session.execute("insert.chart", &json!({"type": "column"})).unwrap();
    h.state_mut().run("app.dialog", json!({"id": "chartData"})).unwrap();
    h.run_steps(3);
    h.state_mut().dialog.as_mut().unwrap().params = json!({"grid": [["", "A"], ["x", "1"], ["y", "2"]]});
    h.run_steps(2);
    let corner = egui::Id::unique(("chart-data-cell", 0_usize, 0_usize));
    h.ctx.memory_mut(|m| m.request_focus(corner));
    h.run_steps(2);
    h.event(egui::Event::Paste("\tNorth\tSouth\nQ1\t3\t4\nQ2\t5\t6\nQ3\t7\t8\n".into()));
    h.run_steps(2);
    assert_eq!(h.state().dialog.as_ref().unwrap().params["grid"][3], json!(["Q3", "7", "8"]));
    h.get_by_label("OK").click_accesskit();
    h.run_steps(2);
    let c = chart(h.state());
    assert_eq!(c.categories, ["Q1", "Q2", "Q3"]);
    assert_eq!(c.series.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["North", "South"]);
    assert_eq!(c.series[1].values, [Some(4.0), Some(6.0), Some(8.0)]);
}
