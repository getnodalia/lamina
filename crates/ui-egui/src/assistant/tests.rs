#![allow(clippy::unwrap_used, clippy::expect_used)]

use lamina_engine::Session;

use super::*;
use crate::Services;

fn app() -> SlideApp {
    SlideApp::new(Session::with_new(), Services::default())
}

fn host(app: &mut SlideApp) -> LaminaHost<'_> {
    LaminaHost { app, lang: Lang::English }
}

/// The shapes of the current slide, as the model reads them.
fn shapes(h: &mut LaminaHost<'_>) -> Vec<Value> {
    h.call("read_slide", &json!({})).unwrap()["shapes"].as_array().cloned().unwrap_or_default()
}

fn find_text(shapes: &[Value], text: &str) -> Option<Value> {
    shapes.iter().find(|s| s["text"].as_str().is_some_and(|t| t.contains(text))).cloned()
}

/// The tools the model is offered: every one named once, each schema an object, and only the
/// ones that leave the deck alone run without being asked about.
#[test]
fn the_tools_are_named_once_and_only_readers_run_unasked() {
    let mut a = app();
    let tools = host(&mut a).tools();
    let mut names: Vec<_> = tools.iter().map(|t| t.name.as_str()).collect();
    names.sort_unstable();
    let before = names.len();
    names.dedup();
    assert_eq!(before, names.len(), "a tool is listed twice");
    for t in &tools {
        assert_eq!(t.schema["type"], "object", "{}", t.name);
        assert!(!t.description.is_empty(), "{}", t.name);
    }
    for edit in [
        "add_slide",
        "set_text",
        "add_text_box",
        "add_shape",
        "style_shapes",
        "format_text",
        "move_shapes",
        "delete_shapes",
        "add_table",
        "add_chart",
        "add_diagram",
        "set_notes",
        "set_transition",
        "run_command",
    ] {
        assert!(tools.iter().any(|t| t.name == edit && !t.read_only), "{edit} must wait for the person");
    }
    for read in ["read_slide", "read_shape", "go_to_slide", "check_accessibility", "list_commands"] {
        assert!(tools.iter().any(|t| t.name == read && t.read_only), "{read} is a reader");
    }
}

/// A slide built from a layout shows up in the snapshot, and a whole turn undoes by the number
/// of steps it made.
#[test]
fn building_a_slide_changes_the_deck_and_undo_takes_it_back() {
    let mut a = app();
    let mut h = host(&mut a);
    let start = h.undo_depth();
    let slides_before = h.context().unwrap()["slides"].as_array().unwrap().len();
    h.call("add_slide", &json!({"layout": "titleAndContent", "title": "Quarterly results", "body": "Revenue up\nCosts down"})).unwrap();
    h.call("set_notes", &json!({"text": "Open with the revenue figure."})).unwrap();
    let depth = h.undo_depth() - start;
    assert!(depth >= 2, "each change is a step, got {depth}");
    let snapshot = h.context().unwrap();
    assert_eq!(snapshot["slides"].as_array().unwrap().len(), slides_before + 1);
    assert!(snapshot.get("undo").is_none(), "undo labels are not part of the snapshot");
    let current = &snapshot["currentSlide"];
    assert_eq!(current["title"], "Quarterly results");
    assert!(current.get("notesBody").is_none(), "the notes' formatting stays out of the snapshot");
    let found = shapes(&mut h);
    assert!(find_text(&found, "Revenue up").is_some());
    h.undo(depth).unwrap();
    assert_eq!(h.context().unwrap()["slides"].as_array().unwrap().len(), slides_before);
}

/// Shapes, text boxes, styling, formatting, moving and deleting go through the commands.
#[test]
fn shapes_can_be_added_styled_moved_and_deleted() {
    let mut a = app();
    let mut h = host(&mut a);
    let made = h
        .call("add_shape", &json!({"preset": "roundRect", "rect": [100, 100, 200, 80], "text": "Launch", "fill": "#336699", "outline": "none"}))
        .unwrap();
    let id = made["id"].as_i64().unwrap();
    let shape = h.call("read_shape", &json!({"id": id})).unwrap();
    assert_eq!(shape["shape"]["fill"]["color"]["base"]["rgb"]["r"], 0x33, "the fill was applied: {shape}");
    assert_eq!(shape["shape"]["line"]["fill"]["kind"], "none", "the outline was removed");
    let applied = h.call("format_text", &json!({"ids": [id], "bold": true, "size": 28, "align": "center"})).unwrap();
    assert_eq!(applied["applied"].as_array().unwrap().len(), 3);
    h.call("move_shapes", &json!({"ids": [id], "x": 300, "y": 200, "w": 240})).unwrap();
    let moved = h.call("read_shape", &json!({"id": id})).unwrap();
    assert!(moved.to_string().contains("300"), "{moved}");
    let text_box = h.call("add_text_box", &json!({"text": "Footnote", "rect": [40, 480, 300, 30]})).unwrap();
    assert!(find_text(&shapes(&mut h), "Footnote").is_some());
    h.call("set_text", &json!({"id": text_box["id"], "text": "Source: finance"})).unwrap();
    assert!(find_text(&shapes(&mut h), "Source: finance").is_some());
    h.call("delete_shapes", &json!({"ids": [id, text_box["id"]]})).unwrap();
    let left = shapes(&mut h);
    assert!(find_text(&left, "Launch").is_none() && find_text(&left, "Source").is_none());
}

/// Tables, charts and diagrams come with their content.
#[test]
fn a_table_a_chart_and_a_diagram_are_built_with_their_content() {
    let mut a = app();
    let mut h = host(&mut a);
    let table =
        h.call("add_table", &json!({"rows": 2, "cols": 2, "cells": [["Region", "Sales"], ["North", 120]], "style": "medium2-accent1"})).unwrap();
    let id = table["id"].as_i64().unwrap();
    let text = h.call("read_shape", &json!({"id": id})).unwrap().to_string();
    assert!(text.contains("North") && text.contains("120"), "{text}");
    let chart = h
        .call(
            "add_chart",
            &json!({"type": "column", "categories": ["Q1", "Q2"], "series": [{"name": "Sales", "values": [3, 5]}], "title": "Sales", "legend": "b"}),
        )
        .unwrap();
    assert!(chart["id"].as_i64().is_some());
    let diagram = h.call("add_diagram", &json!({"kind": "process", "items": ["Plan", "Build", "Ship"]})).unwrap();
    assert!(diagram["id"].as_i64().is_some());
    assert!(h.call("add_table", &json!({"rows": 0, "cols": 3})).is_err());
    assert!(h.call("add_table", &json!({"rows": 500, "cols": 3})).is_err(), "a table has a size limit");
}

/// Files, windows, the show and importing from the disk are not the assistant's to touch.
#[test]
fn forbidden_commands_are_refused_and_hidden() {
    let mut a = app();
    let mut h = host(&mut a);
    for command in [
        "file.save",
        "file.open",
        "ui.dialog",
        "window.next",
        "app.quit",
        "show.fromStart",
        "insert.picture",
        "insert.video",
        "view.slideMaster",
        "edit.copy",
    ] {
        let err = h.call("run_command", &json!({"command": command})).unwrap_err();
        assert!(err.contains("not available"), "{command}: {err}");
    }
    let listed = h.call("list_commands", &json!({})).unwrap();
    let commands = listed["commands"].as_array().unwrap();
    assert!(!commands.is_empty());
    assert!(commands.iter().all(|c| !forbidden(c["id"].as_str().unwrap_or_default())));
    let found = h.call("list_commands", &json!({"query": "transition"})).unwrap();
    assert!(found["commands"].as_array().unwrap().iter().any(|c| c["id"] == "transition.set"));
}

/// Commands the assistant may run still work, and the transition reaches every slide on request.
#[test]
fn run_command_and_the_transition_work() {
    let mut a = app();
    let mut h = host(&mut a);
    h.call("add_slide", &json!({"layout": "titleOnly", "title": "Two"})).unwrap();
    h.call("set_transition", &json!({"kind": "fade", "all": true})).unwrap();
    for index in 0..2 {
        let slide = h.call("read_slide", &json!({"index": index})).unwrap();
        assert_eq!(slide["transition"]["kind"], "fade", "slide {index}");
    }
    h.call("go_to_slide", &json!({"index": 0})).unwrap();
    h.call("run_command", &json!({"command": "slide.duplicate"})).unwrap();
    assert_eq!(h.context().unwrap()["slides"].as_array().unwrap().len(), 3);
}

/// Bad input comes back as a message the model can act on, never a panic.
#[test]
fn bad_input_is_an_error_the_model_can_read() {
    let mut a = app();
    let mut h = host(&mut a);
    assert!(h.call("set_text", &json!({"id": 1})).is_err());
    assert!(h.call("set_text", &json!({"text": "x"})).is_err());
    assert!(h.call("add_text_box", &json!({})).is_err());
    assert!(h.call("format_text", &json!({"ids": [1]})).unwrap_err().contains("nothing to apply"));
    assert!(h.call("format_text", &json!({"ids": [1], "align": "diagonal"})).is_err());
    assert!(h.call("style_shapes", &json!({"ids": [1]})).unwrap_err().contains("nothing to apply"));
    assert!(h.call("move_shapes", &json!({"ids": []})).is_err());
    assert!(h.call("move_shapes", &json!({"ids": [1]})).unwrap_err().contains("nothing to change"));
    assert!(h.call("style_shapes", &json!({"ids": [999_999], "fill": "#FF0000"})).is_err(), "a shape that is not there");
    assert!(h.call("run_command", &json!({"command": "no.such"})).is_err());
    assert!(h.call("nothing", &json!({})).unwrap_err().contains("no tool"));
    assert!(h.undo(1).is_err(), "nothing to undo in a new deck");
}

/// The approval card and the suggestions speak both languages.
#[test]
fn descriptions_and_suggestions_are_in_both_languages() {
    let mut a = app();
    let mut h = host(&mut a);
    let slide = json!({"title": "Roadmap"});
    assert_eq!(h.describe("add_slide", &slide).unwrap(), "Add a slide “Roadmap”");
    assert_eq!(h.describe("add_table", &json!({"rows": 3, "cols": 2})).unwrap(), "Add a 3 × 2 table");
    h.lang = Lang::Spanish;
    assert_eq!(h.describe("add_slide", &slide).unwrap(), "Añadir una diapositiva «Roadmap»");
    assert_eq!(h.describe("add_table", &json!({"rows": 3, "cols": 2})).unwrap(), "Añadir una tabla de 3 × 2");
    assert!(h.describe("run_command", &json!({"command": "slide.duplicate"})).unwrap().starts_with("Ejecutar "));
    assert!(h.describe("read_slide", &json!({})).is_none());
    assert_eq!(h.suggestions(Lang::Spanish).len(), 4);
    assert_eq!(h.suggestions(Lang::English).len(), 4);
}

/// The panel and the button draw inside the real window, open and closed.
#[test]
fn the_button_and_the_panel_draw_in_a_frame() {
    let ctx = egui::Context::default();
    let mut a = app();
    let frame = |a: &mut SlideApp| {
        ctx.run_ui(egui::RawInput::default(), |ui| {
            a.logic(ui.ctx());
            a.ui(ui);
        })
        .drop_without_applying_deltas();
    };
    for _ in 0..4 {
        frame(&mut a);
    }
    assert!(a.assistant.is_some(), "the title bar made the assistant");
    for open in [true, false] {
        if let Some(x) = a.assistant.as_mut() {
            x.open = open;
        }
        frame(&mut a);
        frame(&mut a);
    }
}

/// The chat is open for the presentation it was opened in; another one starts with it closed and
/// the first one still has it open when it comes back.
#[test]
fn the_chat_is_open_per_presentation() {
    let mut a = app();
    let ctx = egui::Context::default();
    assert!(a.show_assistant(&ctx, Some(true)));
    a.session.execute("file.new", &serde_json::Value::Null).unwrap();
    a.assistant_show_for_document();
    assert!(!a.assistant.as_ref().unwrap().open, "the new presentation starts with the chat closed");
    a.show_assistant(&ctx, Some(true));
    a.show_assistant(&ctx, Some(false));
    a.session.set_active(0);
    a.assistant_show_for_document();
    assert!(a.assistant.as_ref().unwrap().open, "closing it in the second leaves the first open");
}

/// A whole slide in one call: the elements land, the answer lists their ids and boxes, and the
/// person's undo takes the call back in one step.
#[test]
fn compose_slide_builds_a_whole_slide_as_one_undo_step() {
    let mut a = app();
    let mut h = host(&mut a);
    let start = h.undo_depth();
    let slides_before = h.context().unwrap()["slides"].as_array().unwrap().len();
    let built = h
        .call(
            "compose_slide",
            &json!({
                "title": "Revenue grew 24%",
                "background": "#0B1F3A",
                "elements": [
                    {"type": "shape", "preset": "roundRect", "rect": [48, 150, 270, 200], "fill": "#1B3A63", "text": "Retail\n$4.2M", "color": "#FFFFFF", "size": 24, "bold": true},
                    {"type": "text", "rect": [48, 380, 600, 60], "text": "Strongest quarter on record", "color": "#FFFFFF", "size": 20},
                    {"type": "chart", "chart": "column", "categories": ["Q1", "Q2", "Q3"], "series": [{"name": "Revenue", "values": [3.1, 3.4, 4.2]}], "rect": [340, 150, 570, 300]},
                    {"type": "table", "cells": [["Region", "Share"], ["North", "40%"], ["South", "60%"]], "rect": [48, 460, 300, 60]}
                ],
                "notes": "Lead with the Q3 figure.",
                "transition": "fade"
            }),
        )
        .unwrap();
    assert_eq!(built["built"].as_array().unwrap().len(), 4, "{built}");
    assert_eq!(built["slide"]["title"], "Revenue grew 24%");
    assert_eq!(h.undo_depth() - start, 1, "one call is one step for the person");
    assert_eq!(h.context().unwrap()["slides"].as_array().unwrap().len(), slides_before + 1);
    h.undo(1).unwrap();
    assert_eq!(h.context().unwrap()["slides"].as_array().unwrap().len(), slides_before, "and one undo takes the slide back");
}

#[test]
fn compose_slide_names_the_element_that_failed_and_what_was_built() {
    let mut a = app();
    let mut h = host(&mut a);
    let slides_before = h.context().unwrap()["slides"].as_array().unwrap().len();
    let depth = h.undo_depth();
    let err =
        h.call("compose_slide", &json!({"elements": [{"type": "text", "text": "ok", "rect": [10, 10, 100, 40]}, {"type": "sparkles"}]})).unwrap_err();
    assert!(err.contains("element 1") && err.contains("sparkles") && err.contains("Built before it"), "{err}");
    assert_eq!(h.context().unwrap()["slides"].as_array().unwrap().len(), slides_before, "a failed call changes nothing");
    assert_eq!(h.undo_depth(), depth, "and leaves no step behind");
    let many: Vec<Value> = (0..45).map(|i| json!({"type": "text", "text": "x", "rect": [i, i, 10, 10]})).collect();
    assert!(h.call("compose_slide", &json!({"elements": many})).unwrap_err().contains("at most"));
}

/// The model gets to look: `view_slide` answers with a PNG of the slide, only that tool is
/// marked visual, and a model that cannot see never offers it.
#[test]
fn view_slide_answers_with_a_picture() {
    let mut a = app();
    let mut h = host(&mut a);
    h.call("add_slide", &json!({"layout": "title", "title": "Hello"})).unwrap();
    let out = h.call_rich("view_slide", &json!({})).unwrap();
    assert_eq!(out.images.len(), 1);
    assert_eq!(out.images[0].media_type, "image/png");
    assert!(out.images[0].data.len() > 200, "a picture, not an empty file");
    assert!(h.call_rich("view_slide", &json!({"index": 999})).unwrap_err().contains("no slide 999"));
    let visual: Vec<_> = h.tools().into_iter().filter(|t| t.visual).map(|t| t.name).collect();
    assert_eq!(visual, vec!["view_slide".to_string()]);
}

/// The automatic check: quiet on a tidy deck, naming each problem once the work has some.
#[test]
fn the_automatic_check_reports_only_real_problems() {
    let mut a = app();
    let mut h = host(&mut a);
    h.call("run_command", &json!({"command": "slide.delete", "params": {"index": 0}})).ok();
    h.call(
        "compose_slide",
        &json!({"title": "Tidy", "elements": [{"type": "text", "text": "One clear point", "rect": [48, 150, 600, 60], "size": 24}]}),
    )
    .unwrap();
    assert_eq!(h.review(), None, "nothing to say about a tidy slide");
    h.call("add_text_box", &json!({"text": "Hangs off the edge", "rect": [800, 150, 400, 60]})).unwrap();
    let said = h.review().expect("a box off the slide is reported");
    assert!(said.contains("runs off the slide") && said.contains("slide 0, shape"), "{said}");
}

#[test]
fn set_design_changes_the_theme_and_batches_refuse_file_commands() {
    let mut a = app();
    let mut h = host(&mut a);
    assert!(h.call("set_design", &json!({})).unwrap_err().contains("nothing to change"));
    let themes = h.call("list_themes", &json!({})).unwrap();
    let name = themes["themes"][0]["name"].as_str().or_else(|| themes["themes"][0].as_str()).unwrap().to_string();
    h.call("set_design", &json!({"theme": name, "fonts": {"major": "Georgia", "minor": "Verdana"}})).unwrap();
    assert_eq!(h.context().unwrap()["fonts"]["major"], "Georgia");
    let err = h
        .call("run_commands", &json!({"commands": [{"command": "design.background", "params": {"color": "#FFFFFF"}}, {"command": "file.save"}]}))
        .unwrap_err();
    assert!(err.contains("command 1") && err.contains("not available"), "{err}");
    assert!(h.call("run_commands", &json!({"commands": []})).is_err());
}

#[test]
fn icons_can_be_found_and_added_with_a_colour() {
    let mut a = app();
    let mut h = host(&mut a);
    let found = h.call("list_icons", &json!({"query": "arrow"})).unwrap();
    let name = found["icons"][0]["name"].as_str().unwrap().to_string();
    let made = h.call("add_icon", &json!({"name": name, "rect": [100, 100, 64, 64], "fill": "#C0392B"})).unwrap();
    assert!(made["id"].is_number(), "{made}");
}

/// Builds a showcase deck the way a model would, with `set_design` and one `compose_slide` per
/// slide, and writes a picture of every slide to `LAMINA_SHOWCASE_DIR`. Run it by hand:
/// `LAMINA_SHOWCASE_DIR=/tmp/deck cargo test -p lamina-ui-egui --lib showcase -- --ignored`.
#[test]
#[ignore = "writes pictures for a person to look at"]
fn showcase_deck_is_built_from_tool_calls_and_drawn() {
    let Ok(dir) = std::env::var("LAMINA_SHOWCASE_DIR") else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let dark = std::env::var("LAMINA_SHOWCASE_DARK").is_ok();
    let (ink, soft, card, bg) = if dark { ("#F4F7FA", "#B8C4D4", "#16294A", "#0B1F3A") } else { ("#0B1F3A", "#4A5B73", "#E6EEF6", "#FFFFFF") };
    let mut a = app();
    let mut h = host(&mut a);
    h.call(
        "set_design",
        &json!({
            "colors": {"dk1": "#0B1F3A", "lt1": "#FFFFFF", "dk2": "#16294A", "lt2": "#F4F7FA", "accent1": "#1AA6B7", "accent2": "#F2A33A", "accent3": "#3C6DF0", "accent4": "#7A5AF8", "accent5": "#2FB67C", "accent6": "#E5484D"},
            "fonts": {"major": "Georgia", "minor": "Verdana"},
        }),
    )
    .unwrap();
    let (n1, n2, n3) = if dark { ("#4FD1E0", "#F7B955", "#5ADBA0") } else { ("#0E7C8A", "#B25E00", "#1B7F55") };
    let title_style =
        json!({"rect": [48, 32, 864, 80], "size": 38, "bold": true, "color": ink, "anchor": "middle", "align": "left", "font": "Georgia"});
    let calls = [
        json!({"index": 0, "clear": true, "title": "Harbor 2027 product plan", "titleStyle": {"rect": [48, 320, 820, 110], "size": 54, "bold": true, "color": "#FFFFFF", "font": "Georgia", "anchor": "top", "align": "left"}, "background": "#0B1F3A", "notes": "Open with the headline: the plan doubles reach without doubling cost.", "elements": [
            {"type": "shape", "preset": "rect", "rect": [48, 300, 120, 6], "fill": "accent1"},
            {"type": "text", "text": "Three bets, one roadmap, a launch every quarter", "rect": [48, 436, 820, 40], "size": 22, "color": "#B8C4D4"}]}),
        json!({"title": "Reach doubled while cost per user fell", "titleStyle": title_style.clone(), "background": bg, "notes": "Three numbers carry the story. Pause on the third.", "elements": [
            {"type": "shape", "preset": "roundRect", "radius": 14, "rect": [48, 150, 270, 250], "fill": card},
            {"type": "shape", "preset": "roundRect", "radius": 14, "rect": [345, 150, 270, 250], "fill": card},
            {"type": "shape", "preset": "roundRect", "radius": 14, "rect": [642, 150, 270, 250], "fill": card},
            {"type": "text", "text": "2.1×", "rect": [72, 175, 220, 100], "size": 76, "bold": true, "color": n1, "font": "Georgia"},
            {"type": "text", "text": "monthly active users, year on year", "rect": [72, 290, 220, 80], "size": 18, "color": ink},
            {"type": "text", "text": "−31%", "rect": [369, 175, 220, 100], "size": 76, "bold": true, "color": n2, "font": "Georgia"},
            {"type": "text", "text": "cost to serve one user", "rect": [369, 290, 220, 80], "size": 18, "color": ink},
            {"type": "text", "text": "94%", "rect": [666, 175, 220, 100], "size": 76, "bold": true, "color": n3, "font": "Georgia"},
            {"type": "text", "text": "of customers renewed", "rect": [666, 290, 220, 80], "size": 18, "color": ink}]}),
        json!({"title": "Revenue grew 24% in Q3, led by retail", "titleStyle": title_style.clone(), "background": bg, "notes": "Q3 was the strongest quarter on record, driven by retail.", "elements": [
            {"type": "chart", "chart": "column", "categories": ["Q1", "Q2", "Q3", "Q4 plan"], "series": [{"name": "Revenue ($M)", "values": [3.1, 3.4, 4.2, 5.0]}], "title": "Revenue by quarter ($M)", "dataLabels": true, "color": ink, "rect": [48, 130, 560, 370]},
            {"type": "icon", "name": "trending-up", "rect": [650, 150, 44, 44], "fill": "accent1"},
            {"type": "text", "text": "Retail", "rect": [706, 150, 200, 44], "size": 24, "bold": true, "color": ink, "anchor": "middle"},
            {"type": "text", "text": "Retail added $0.8M, more than every other line together.", "rect": [650, 205, 262, 100], "size": 18, "color": soft},
            {"type": "icon", "name": "users", "rect": [650, 330, 44, 44], "fill": "accent2"},
            {"type": "text", "text": "Accounts", "rect": [706, 330, 200, 44], "size": 24, "bold": true, "color": ink, "anchor": "middle"},
            {"type": "text", "text": "Net new accounts grew 18% with no extra sales hires.", "rect": [650, 385, 262, 100], "size": 18, "color": soft}]}),
        json!({"title": "Four steps take us from pilot to launch", "titleStyle": title_style.clone(), "background": bg, "notes": "Each stage has one owner and one date.", "elements": [
            {"type": "diagram", "kind": "process", "rect": [48, 170, 864, 220], "items": ["Pilot with 20 teams", "Fix the top five issues", "Open the beta", "Launch in Q4"]},
            {"type": "text", "text": "Every stage has one owner, one date and one measure of success.", "rect": [48, 430, 864, 50], "size": 20, "color": soft}]}),
        json!({"title": "North leads, south is catching up", "titleStyle": title_style.clone(), "background": bg, "notes": "North is the largest region but south grows faster.", "elements": [
            {"type": "table", "cells": [["Region", "Revenue ($M)", "Growth", "Customers"], ["North", "2.4", "+12%", "1,840"], ["South", "1.1", "+31%", "760"], ["East", "0.7", "+9%", "410"]], "style": "medium2-accent1", "rect": [48, 140, 864, 240]},
            {"type": "text", "text": "South grows 2.6× faster than north on a smaller base.", "rect": [48, 410, 864, 50], "size": 20, "color": soft}]}),
        json!({"title": "Approve the plan and we start hiring in January", "titleStyle": {"rect": [48, 220, 780, 150], "size": 46, "bold": true, "color": "#FFFFFF", "font": "Georgia", "anchor": "top", "align": "left"}, "background": "#0B1F3A", "notes": "Close on the ask.", "elements": [
            {"type": "shape", "preset": "rect", "rect": [48, 200, 120, 6], "fill": "accent2"},
            {"type": "text", "text": "Decision needed by 15 December", "rect": [48, 390, 780, 40], "size": 22, "color": "#F2A33A"}]}),
    ];
    for (n, c) in calls.iter().enumerate() {
        let mut c = c.clone();
        if n > 0 {
            c["layout"] = json!("blank");
        }
        h.call("compose_slide", &c).unwrap_or_else(|e| panic!("slide {n}: {e}"));
        h.call("set_transition", &json!({"kind": "fade", "duration": 500})).unwrap();
    }
    let said = h.review();
    eprintln!("review: {}", said.unwrap_or_else(|| "clean".into()));
    let slides = h.context().unwrap()["slides"].as_array().unwrap().len();
    for i in 0..slides {
        assert_eq!(h.call_rich("view_slide", &json!({"index": i})).unwrap().images.len(), 1);
        let doc = &h.app.session.active().unwrap().doc;
        let png = lamina_render::render_slide(doc, i, &lamina_render::RenderOpts { scale: 1.5, ..Default::default() }).to_png();
        std::fs::write(format!("{dir}/slide-{i}.png"), png).unwrap();
    }
}
