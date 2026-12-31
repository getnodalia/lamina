//! Chart Design › Add Chart Element: the menu switches the chart's elements.

use egui_kittest::kittest::Queryable;
use serde_json::json;

use crate::SlideApp;
use crate::dialogs::size_position_tests::harness;

fn chart(app: &SlideApp) -> lamina_model::Chart {
    let st = app.session.active().unwrap();
    st.selected_shapes().into_iter().find_map(|x| if let lamina_model::ShapeKind::Chart(c) = &x.kind { Some((**c).clone()) } else { None }).unwrap()
}

#[test]
fn the_elements_menu_switches_axis_titles_and_gridlines() {
    let mut h = harness();
    h.state_mut().session.execute("insert.chart", &json!({"type": "column"})).unwrap();
    h.state_mut().ui.tab = "Chart Design".into();
    h.run_steps(3);
    for path in [["Axis Titles", "Primary Vertical"], ["Gridlines", "Minor"]] {
        h.get_by_label_contains("Add Chart").click();
        h.run_steps(3);
        h.get_by_label_contains(path[0]).click();
        h.run_steps(3);
        h.get_by_label(path[1]).click();
        h.run_steps(3);
    }
    let c = chart(h.state());
    assert_eq!(c.axis_titles, (None, Some("Axis Title".into())));
    assert!(c.minor_gridlines, "and the chart stays selected");
}
