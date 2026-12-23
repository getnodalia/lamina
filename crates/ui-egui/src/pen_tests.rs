//! Drawing on a slide with the pen of a tablet, through whole headless frames: every point it
//! reports, each with its pressure, and its eraser end.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use egui::{Event, Modifiers, Pen, PenTool, PointerButton, Pos2, pos2};
use lamina_engine::{Session, tools::ToolKind};

use crate::{Services, SlideApp};

type Harness = egui_kittest::Harness<'static, SlideApp>;

fn harness() -> Harness {
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
        |ui, app: &mut SlideApp| {
            app.logic(ui.ctx());
            app.ui(ui);
        },
        SlideApp::new(Session::with_new(), Services::default()),
    );
    h.run_steps(3);
    h.state_mut().session.set_tool(ToolKind::Ink { mode: "pen".into(), color: lamina_model::Rgba::rgb(20, 20, 20), width: 4.0 });
    h.run_steps(1);
    h
}

/// `events` in one frame: `Harness::event` would give each a frame of its own.
fn frame(h: &mut Harness, events: impl IntoIterator<Item = Event>) {
    h.input_mut().events.extend(events);
    h.run_steps(1);
}

fn pen(tool: PenTool, pressure: f32) -> Event {
    Event::Pen(Some(Pen { tool, in_contact: pressure > 0.0, pressure: Some(pressure), ..Default::default() }))
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

/// `points` reports from `from` to `to` inside one frame, pressing harder on the way.
fn stroke(h: &mut Harness, tool: PenTool, (from, to): (Pos2, Pos2), points: usize) {
    frame(h, [pen(tool, 0.0), Event::PointerMoved(from)]);
    frame(h, [pen(tool, 0.2), button(from, true)]);
    let at = |k: usize| k as f32 / points as f32;
    frame(h, (1..=points).flat_map(|k| [pen(tool, 0.2 + 0.8 * at(k)), Event::PointerMoved(from.lerp(to, at(k)))]));
    frame(h, [pen(tool, 0.0), button(to, false)]);
}

fn strokes(h: &Harness) -> Vec<lamina_model::InkStroke> {
    let shapes = &h.state().session.active().unwrap().doc.slides[0].shapes;
    shapes
        .iter()
        .filter_map(|s| if let lamina_model::ShapeKind::Ink { strokes } = &s.kind { Some(strokes.clone()) } else { None })
        .flatten()
        .collect()
}

#[test]
fn the_ink_pen_follows_a_tablet_pen_between_frames() {
    let mut h = harness();
    let c = h.state().slide_rect.unwrap().center();
    stroke(&mut h, PenTool::Tip, (c - egui::vec2(150.0, 0.0), c + egui::vec2(150.0, 0.0)), 30);
    let drawn = strokes(&h);
    let [s] = drawn.as_slice() else { panic!("one stroke: {drawn:?}") };
    assert!(s.points.len() >= 30, "every point, not one a frame: {}", s.points.len());
    let (first, last) = (s.points[0].2, s.points[s.points.len() - 1].2);
    assert!((first - 0.2).abs() < 0.03 && last > 0.97, "from light to full: {first} {last}");
}

#[test]
fn a_tap_leaves_a_dot_and_the_eraser_end_erases() {
    let mut h = harness();
    let c = h.state().slide_rect.unwrap().center();
    stroke(&mut h, PenTool::Tip, (c - egui::vec2(150.0, 0.0), c + egui::vec2(150.0, 0.0)), 30);
    let dot = pos2(c.x, c.y + 120.0);
    stroke(&mut h, PenTool::Tip, (dot, dot), 0);
    assert_eq!(strokes(&h).len(), 2);
    // Across the line inside one frame: the points on the way erase too.
    stroke(&mut h, PenTool::Eraser, (c - egui::vec2(0.0, 60.0), c + egui::vec2(0.0, 60.0)), 60);
    assert_eq!(strokes(&h).len(), 1, "the line is gone, the dot stays");
    assert!(matches!(h.state().session.tool.kind, ToolKind::Ink { .. }), "the pen is still in hand");
}
