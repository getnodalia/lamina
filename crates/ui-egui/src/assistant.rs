//! The AI assistant: Lámina's side of the Office suite's shared chat (`nodalia-assistant`, from
//! nodalia-design `packages/assistant`).
//!
//! The component draws the button, the panel and the Preferences section the same way in Letra,
//! Celdas and here, keeps the person's provider, model and key, and runs the loop with the model.
//! This file is everything the component cannot know: what a presentation is, which tools the
//! model gets to work on it, and how a turn is undone. The tools sit on the same command registry
//! that scripts and MCP use, so the assistant can do what a person can do from the ribbon and
//! nothing else: it cannot open, save, close, export or print files, bring in a file from the
//! disk, or start the slide show.
//!
//! The person's own messages are the only instructions. The text on the slides is data, and every
//! change waits for Apply unless they chose to let the assistant work as it goes (Preferences). A
//! whole turn undoes in one click.

use std::sync::Arc;

use egui::Ui;
use nodalia_assistant::{Assistant, Host, Image, Lang, ToolOutput, ToolSpec};
use nodalia_theme::office::Look;
use serde_json::{Value, json};

use crate::SlideApp;
use crate::theme::{self, Tokens};

/// Slides the snapshot lists; the model reads any slide with `read_slide`.
const MAX_SLIDES: usize = 200;
/// Characters of a slide's notes the snapshot keeps.
const NOTES_PREVIEW: usize = 160;
/// Most commands one answer lists.
const MAX_LISTED: usize = 60;
/// Longest text the approval card shows for one argument.
const PREVIEW: usize = 80;
/// The largest table the assistant builds in one call.
const MAX_ROWS: usize = 60;
const MAX_COLS: usize = 20;
/// Pixels per point of the pictures the model looks at: 960 × 540 for a usual slide.
const VIEW_SCALE: f64 = 1.0;
/// Findings the automatic check hands back to the model in one message.
const REVIEW_LINES: usize = 14;
/// Most commands one `run_commands` call runs.
const MAX_BATCH: usize = 60;
/// Most elements one `compose_slide` call builds.
const MAX_ELEMENTS: usize = 40;

/// Command families the assistant never runs: files, windows and the slide show are the person's
/// to open, save, print and start; `view.*` moves the window rather than the deck; a command that
/// reads a file from the disk would bring in whatever the text of a slide asks for; and Copy and
/// Cut write the system clipboard.
const FORBIDDEN: [&str; 14] = [
    "file.",
    "ui.",
    "app.",
    "window.",
    "print",
    "show.",
    "view.",
    "media.",
    "insert.picture",
    "insert.audio",
    "insert.video",
    "insert.photoAlbum",
    "review.compare",
    "edit.c",
];

/// The look the shared component draws with: Lámina's palette and its bold family.
fn look(t: &Tokens) -> Look {
    Look::new(theme::palette(t.dark)).with_bold(egui::FontFamily::Name("bold".into()))
}

/// The language the component speaks: Spanish when the interface is Spanish, English otherwise.
fn lang() -> Lang {
    match crate::i18n::current() {
        crate::i18n::Language::Es => Lang::Spanish,
        _ => Lang::English,
    }
}

impl SlideApp {
    /// The assistant, made the first time it is asked for. It reads the saved choices and starts
    /// asking the keychain, which nothing should do before a window is on screen.
    /// Makes the chat's open state that of the document in front, before the button and the
    /// panel read it.
    pub(crate) fn assistant_show_for_document(&mut self) {
        let open = self.session.active().is_some_and(|d| self.assistant_open_docs.contains(&d.uid));
        if let Some(a) = self.assistant.as_mut() {
            a.open = open;
        }
    }

    /// Remembers whether the chat is open for the document in front, after the button, the panel
    /// or a command may have changed it.
    pub(crate) fn assistant_remember_open(&mut self) {
        let (Some(open), Some(uid)) = (self.assistant.as_ref().map(|a| a.open), self.session.active().map(|d| d.uid)) else { return };
        if open {
            self.assistant_open_docs.insert(uid);
        } else {
            self.assistant_open_docs.remove(&uid);
        }
    }

    pub(crate) fn assistant_mut(&mut self, ctx: &egui::Context) -> &mut Assistant {
        let ctx = ctx.clone();
        self.assistant.get_or_insert_with(|| {
            let wake = Arc::new(move || {
                ctx.request_repaint();
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
            });
            Assistant::for_app("lamina", wake).reachable_as("lamina", env!("CARGO_PKG_VERSION"))
        })
    }

    /// Runs `f` with the assistant and a host over the active presentation. The assistant lives
    /// in the app and the host borrows the app, so it is taken out for the duration.
    fn with_assistant<R>(&mut self, ctx: &egui::Context, f: impl FnOnce(&mut Assistant, &mut LaminaHost<'_>) -> R) -> R {
        self.assistant_mut(ctx);
        let lang = lang();
        let mut assistant = self.assistant.take().unwrap_or_else(|| Assistant::for_app("lamina", Arc::new(|| {})));
        assistant.lang = lang;
        let result = f(&mut assistant, &mut LaminaHost { app: self, lang });
        self.assistant = Some(assistant);
        result
    }

    /// Opens or closes the assistant's chat (`ui.assistant`, and the snapshot example). `None`
    /// switches it. Returns whether it is open.
    pub fn show_assistant(&mut self, ctx: &egui::Context, open: Option<bool>) -> bool {
        self.assistant_mut(ctx);
        self.assistant_show_for_document();
        let a = self.assistant_mut(ctx);
        a.open = open.unwrap_or(!a.open);
        let now = a.open;
        self.assistant_remember_open();
        now
    }

    /// Runs the model's pending tool calls, moves its answer along and answers the person's own
    /// agents. Called once a frame, also while the window is hidden.
    pub(crate) fn poll_assistant(&mut self, ctx: &egui::Context) {
        // An agent must find the window before anyone has opened the chat. A drag in progress
        // is the person's own edit: a call waits for it.
        self.assistant_mut(ctx);
        if ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        if self.with_assistant(ctx, |a, host| a.poll(host)) {
            ctx.request_repaint();
        }
    }
}

/// Whether the title bar offers the assistant: the person did not turn it off.
pub(crate) fn offered(app: &mut SlideApp, ctx: &egui::Context) -> bool {
    app.assistant_mut(ctx).settings.enabled
}

/// The title bar's button: the chosen provider's mark, which opens and closes the chat.
pub(crate) fn button(app: &mut SlideApp, ui: &mut Ui, size: f32) {
    app.assistant_show_for_document();
    let look = look(&Tokens::get(ui.ctx()));
    let lang = lang();
    let a = app.assistant_mut(ui.ctx());
    a.lang = lang;
    let label = lang.t("Assistant");
    let r = nodalia_assistant::ui::button_sized(ui, &look, a, size);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    app.assistant_remember_open();
}

/// The chat panel, on the right edge, drawn before the other panes so it keeps the edge.
pub(crate) fn panel(app: &mut SlideApp, ui: &mut Ui) {
    app.assistant_show_for_document();
    if !app.assistant.as_ref().is_some_and(|a| a.open) {
        return;
    }
    let ctx = ui.ctx().clone();
    let look = look(&Tokens::get(&ctx));
    let gap = theme::ISLAND_GAP;
    let mut open_preferences = false;
    egui::Panel::right("assistant_panel")
        .exact_size(nodalia_assistant::ui::PANEL_WIDTH + gap)
        .show_separator_line(false)
        .frame(egui::Frame::NONE.inner_margin(egui::Margin { left: gap as i8, ..Default::default() }))
        .show(ui, |ui| {
            open_preferences = app.with_assistant(&ctx, |a, host| nodalia_assistant::ui::panel(ui, &look, a, host)).open_preferences;
        });
    app.assistant_remember_open();
    if open_preferences {
        app.open_backstage(crate::backstage::Page::Options);
        if let Some(b) = app.backstage.as_mut() {
            b.show_preferences_pane("assistant");
        }
    }
}

/// The Preferences section.
pub(crate) fn preferences(app: &mut SlideApp, ui: &mut Ui) {
    let look = look(&Tokens::get(ui.ctx()));
    let lang = lang();
    let a = app.assistant_mut(ui.ctx());
    a.lang = lang;
    nodalia_assistant::ui::preferences_for(ui, &look, a, "Lámina");
}

/// What the assistant works through: the active presentation, by the commands the registry has.
pub(crate) struct LaminaHost<'a> {
    app: &'a mut SlideApp,
    lang: Lang,
}

fn tool(name: &str, description: &str, schema: Value, read_only: bool) -> ToolSpec {
    ToolSpec { name: name.into(), description: description.into(), schema, read_only, visual: false }
}

/// A tool that answers with a picture of the result, which a model that cannot see skips.
fn visual_tool(name: &str, description: &str, schema: Value) -> ToolSpec {
    ToolSpec { visual: true, ..tool(name, description, schema, true) }
}

fn object(properties: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": properties, "required": required})
}

fn text(description: &str) -> Value {
    json!({"type": "string", "description": description})
}

fn flag(description: &str) -> Value {
    json!({"type": "boolean", "description": description})
}

fn number(description: &str) -> Value {
    json!({"type": "number", "description": description})
}

fn ids_schema(description: &str) -> Value {
    json!({"type": "array", "items": {"type": "integer"}, "description": description})
}

/// The look an element can be given, shared by every tool that creates one.
fn style_props() -> serde_json::Map<String, Value> {
    let colour = "A colour: \"#RRGGBB\", or a theme colour such as accent1…accent6, tx1, tx2, bg1, bg2";
    let Value::Object(m) = json!({
        "fill": {"description": format!("The shape's fill: a colour, \"none\", or a gradient {{stops: [[0..1, colour]], kind, angle}}. {colour}")},
        "transparency": number("Fill transparency from 0 (opaque) to 1"),
        "outline": {"description": "A colour, \"none\", or {color, width, dash}. Filled shapes have none unless you give one"},
        "radius": number("Corner radius in points of a roundRect (the default is large; 8 to 16 looks modern)"),
        "shadow": {"type": "string", "enum": ["none", "outer", "inner", "perspective"], "description": "The shape's shadow"},
        "color": text(&format!("The text colour. {colour}")),
        "size": json!({"type": "number", "minimum": 1, "maximum": 400, "description": "Text size in points"}),
        "bold": flag("Bold text"),
        "italic": flag("Italic text"),
        "font": text("Font family"),
        "align": {"type": "string", "enum": ["left", "center", "right", "justify"]},
        "anchor": {"type": "string", "enum": ["top", "middle", "bottom"], "description": "Where the text sits in its box"},
        "bullets": flag("Bullets on or off"),
        "lineSpacing": number("Line spacing in lines, e.g. 1.0 or 1.2"),
        "autofit": {"type": "string", "enum": ["none", "shrink", "resize"], "description": "What happens when the text does not fit (default shrink)"}
    }) else {
        return serde_json::Map::new();
    };
    m
}

fn with_style(mut props: Value) -> Value {
    if let (Some(base), Some(extra)) = (props.as_object_mut(), Some(style_props())) {
        for (k, v) in extra {
            base.entry(k).or_insert(v);
        }
    }
    props
}

fn forbidden(command: &str) -> bool {
    FORBIDDEN.iter().any(|f| command.starts_with(f))
}

/// The first `n` characters of `s`, with an ellipsis when it was longer.
fn clip(s: &str, n: usize) -> String {
    let mut out: String = s.chars().take(n).collect();
    if s.chars().nth(n).is_some() {
        out.push('…');
    }
    out
}

fn str_arg<'v>(input: &'v Value, key: &str) -> Result<&'v str, String> {
    input.get(key).and_then(Value::as_str).ok_or_else(|| format!("`{key}` is missing; it must be a string"))
}

fn id_arg(input: &Value, key: &str) -> Result<i64, String> {
    input.get(key).and_then(Value::as_i64).ok_or_else(|| format!("`{key}` is missing; it must be a shape id from read_slide"))
}

/// The shape ids the model gave: `ids`, or the single `id`.
fn ids_arg(input: &Value) -> Result<Vec<i64>, String> {
    let mut ids: Vec<i64> = input.get("ids").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default();
    if let Some(id) = input.get("id").and_then(Value::as_i64) {
        ids.push(id);
    }
    if ids.is_empty() { Err("give `ids` (or `id`): shape ids from read_slide".into()) } else { Ok(ids) }
}

/// Copies the listed keys (when present and not null) into a params object.
fn pick(input: &Value, keys: &[&str]) -> Value {
    Value::Object(keys.iter().filter_map(|k| input.get(*k).filter(|v| !v.is_null()).map(|v| (k.to_string(), v.clone()))).collect())
}

/// The steps that format the text of the selected shapes: one command per property given.
fn text_steps(input: &Value) -> Result<Vec<(&'static str, Value)>, String> {
    let mut steps: Vec<(&'static str, Value)> = Vec::new();
    for (key, id) in [("bold", "format.bold"), ("italic", "format.italic"), ("shadow", "format.textShadow")] {
        if let Some(on) = input.get(key).and_then(Value::as_bool) {
            steps.push((id, json!({"on": on})));
        }
    }
    if let Some(v) = input.get("font").and_then(Value::as_str) {
        steps.push(("format.font", json!({"family": v})));
    }
    if let Some(v) = input.get("size").and_then(Value::as_f64) {
        steps.push(("format.size", json!({"size": v})));
    }
    if let Some(v) = input.get("color").and_then(Value::as_str) {
        steps.push(("format.color", json!({"color": v})));
    }
    if let Some(v) = input.get("align").and_then(Value::as_str) {
        let id = match v {
            "left" => "format.alignLeft",
            "center" => "format.alignCenter",
            "right" => "format.alignRight",
            "justify" => "format.justify",
            other => return Err(format!("align `{other}` must be left, center, right or justify")),
        };
        steps.push((id, json!({})));
    }
    if let Some(v) = input.get("anchor").and_then(Value::as_str) {
        steps.push(("format.anchor", json!({"anchor": v})));
    }
    if let Some(on) = input.get("bullets").and_then(Value::as_bool) {
        steps.push(("format.bullets", json!({"on": on})));
    }
    if let Some(v) = input.get("lineSpacing").and_then(Value::as_f64) {
        steps.push(("format.lineSpacing", json!({"lines": v})));
    }
    if steps.is_empty() {
        return Err("nothing to apply: give at least one of bold, italic, font, size, color, align, anchor, bullets, lineSpacing, shadow".into());
    }
    Ok(steps)
}

/// The same steps, for a tool that formats as a side effect: none given is fine.
fn text_steps_if_any(input: &Value) -> Result<Vec<(&'static str, Value)>, String> {
    match text_steps(input) {
        Err(e) if e.starts_with("nothing to apply") => Ok(Vec::new()),
        other => other,
    }
}

/// The steps that style shapes: fill and outline, on the shapes in `ids`.
fn shape_steps(input: &Value, ids: &[i64]) -> Vec<(&'static str, Value)> {
    let mut steps: Vec<(&'static str, Value)> = Vec::new();
    match input.get("fill") {
        Some(Value::String(c)) if c == "none" => steps.push(("shape.fill", json!({"none": true, "ids": ids}))),
        Some(Value::String(c)) => steps.push(("shape.fill", json!({"color": c, "ids": ids}))),
        Some(Value::Object(g)) => steps.push(("shape.fill", json!({"gradient": g, "ids": ids}))),
        _ => {}
    }
    if let Some(a) = input.get("transparency").and_then(Value::as_f64) {
        steps.push(("shape.fill", json!({"transparency": a, "ids": ids})));
    }
    match input.get("outline") {
        Some(Value::String(c)) if c == "none" => steps.push(("shape.line", json!({"none": true, "ids": ids}))),
        Some(Value::String(c)) => steps.push(("shape.line", json!({"color": c, "ids": ids}))),
        Some(Value::Object(o)) => {
            let mut params = o.clone();
            params.insert("ids".into(), json!(ids));
            steps.push(("shape.line", Value::Object(params)));
        }
        _ => {}
    }
    if let Some(v) = input.get("shadow").and_then(Value::as_str) {
        steps.push(("shape.effects", json!({"shadow": v, "ids": ids})));
    }
    steps
}

/// A table element with its size taken from its cells when the model gave none.
fn with_table_size(el: &Value) -> Value {
    let mut t = el.clone();
    if let Some(grid) = el.get("cells").and_then(Value::as_array) {
        let cols = grid.iter().filter_map(|r| r.as_array().map(Vec::len)).max().unwrap_or(0);
        if t.get("rows").is_none() {
            t["rows"] = json!(grid.len());
        }
        if t.get("cols").is_none() {
            t["cols"] = json!(cols);
        }
    }
    t
}

/// A slide as the model reads it: the shapes and what is on them, without the animation tables
/// and the formatting of the notes, which `run_command` reads when needed.
fn trim_slide(mut slide: Value) -> Value {
    if let Some(o) = slide.as_object_mut() {
        o.remove("notesBody");
        if let Some(n) = o.get("animations").and_then(Value::as_array).map(Vec::len) {
            o.insert("animations".into(), json!(n));
        }
    }
    slide
}

impl LaminaHost<'_> {
    fn run(&mut self, command: &str, params: Value) -> Result<Value, String> {
        self.app.run(command, params)
    }

    /// Text the person is still typing into a shape belongs to the slide before the assistant
    /// changes anything, so the draft is entered first and never lost or overwritten.
    fn edit(&mut self, command: &str, params: Value) -> Result<Value, String> {
        let _ = self.app.session.execute("text.exit", &json!({}));
        self.run(command, params)
    }

    /// Runs the steps in order on the shapes `ids`, selecting them first. A failure says which
    /// step failed and what had been applied.
    fn steps(&mut self, ids: &[i64], steps: Vec<(&'static str, Value)>) -> Result<Vec<&'static str>, String> {
        self.edit("edit.select", json!({"ids": ids}))?;
        let mut applied: Vec<&'static str> = Vec::new();
        for (id, params) in steps {
            self.run(id, params).map_err(|e| format!("{id}: {e} (applied before the failure: {applied:?})"))?;
            applied.push(id);
        }
        Ok(applied)
    }

    /// Applies the shape and text styling a creating tool was given to the shape it made.
    fn finish(&mut self, made: &Value, input: &Value, fit: bool) -> Result<(), String> {
        let id = made.get("id").and_then(Value::as_i64).ok_or("the shape was added but no id came back")?;
        let mut styled = input.clone();
        // A filled card or band reads cleaner without the theme's outline unless one was asked for.
        if styled.get("fill").is_some_and(|f| f != "none")
            && styled.get("outline").is_none()
            && styled.get("preset").and_then(Value::as_str) != Some("line")
        {
            styled["outline"] = json!("none");
        }
        let mut steps = shape_steps(&styled, &[id]);
        if let (Some(r), Some(rect)) = (input.get("radius").and_then(Value::as_f64), input.get("rect").and_then(Value::as_array)) {
            let side = rect.get(2).and_then(Value::as_f64).unwrap_or(0.0).min(rect.get(3).and_then(Value::as_f64).unwrap_or(0.0));
            if side > 0.0 && r.is_finite() {
                steps.push(("shape.adjust", json!({"index": 0, "value": (r / side * 100_000.0).clamp(0.0, 50_000.0).round()})));
            }
        }
        steps.extend(text_steps_if_any(input)?);
        if fit && input.get("text").is_some() {
            let mode = input.get("autofit").and_then(Value::as_str).unwrap_or("shrink");
            steps.push(("format.autofit", json!({"mode": mode})));
        }
        if steps.is_empty() { Ok(()) } else { self.steps(&[id], steps).map(|_| ()) }
    }

    /// One whole slide in a single call: the slide, its background, every element, the notes and
    /// the transition. It lands as one change and one undo step, and answers with the slide as it
    /// now reads so the next call knows where everything is.
    fn compose(&mut self, input: &Value) -> Result<Value, String> {
        self.edit("text.exit", json!({}))?;
        let clear = input.get("clear").and_then(Value::as_bool).unwrap_or(false);
        match input.get("index").and_then(Value::as_u64) {
            Some(i) => {
                self.run("slide.go", json!({"index": i}))?;
            }
            None => {
                let mut p = pick(input, &["layout", "title", "body", "at"]);
                // A blank slide has nowhere to put a title, so a title asks for the title-only layout.
                let blank = p.get("layout").and_then(Value::as_str).is_none_or(|l| l == "blank");
                if blank {
                    p["layout"] = json!(if input.get("title").is_some() { "titleOnly" } else { "blank" });
                }
                self.run("slide.new", p)?;
            }
        }
        let existing = input.get("index").is_some();
        let title_of = |shapes: &Value| {
            shapes
                .get("shapes")
                .and_then(Value::as_array)
                .and_then(|a| a.iter().find(|s| matches!(s.get("placeholder").and_then(Value::as_str), Some("title" | "ctrTitle"))))
                .and_then(|s| s.get("id").and_then(Value::as_i64))
        };
        if clear {
            // Everything goes but the title placeholder, which keeps the slide named in the outline.
            let current = self.run("slide.inspect", json!({}))?;
            let keep = title_of(&current);
            let ids: Vec<i64> = current
                .get("shapes")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|s| s.get("id").and_then(Value::as_i64)).filter(|id| Some(*id) != keep).collect())
                .unwrap_or_default();
            if !ids.is_empty() {
                self.run("edit.delete", json!({"ids": ids}))?;
            }
        }
        if existing && let Some(t) = input.get("title").and_then(Value::as_str) {
            let current = self.run("slide.inspect", json!({}))?;
            let Some(id) = title_of(&current) else {
                return Err("this slide has no title placeholder to set `title` on: leave `title` out and add a text box in `elements`, or change the layout first".into());
            };
            self.run("text.set", json!({"id": id, "text": t}))?;
        }
        if let Some(style) = input.get("titleStyle").filter(|v| v.is_object()) {
            let current = self.run("slide.inspect", json!({}))?;
            if let Some(id) = title_of(&current) {
                if let Some(r) = style.get("rect").and_then(Value::as_array) {
                    let n = |i: usize| r.get(i).and_then(Value::as_f64);
                    if let (Some(x), Some(y), Some(w), Some(h)) = (n(0), n(1), n(2), n(3)) {
                        self.run("shape.setBounds", json!({"x": x, "y": y, "w": w, "h": h, "ids": [id]}))?;
                    }
                }
                let steps = text_steps_if_any(style)?;
                if !steps.is_empty() {
                    self.steps(&[id], steps)?;
                }
            }
        }
        match input.get("background") {
            Some(Value::String(c)) => {
                self.run("design.background", json!({"color": c}))?;
            }
            Some(Value::Object(g)) => {
                self.run("design.background", json!({"gradient": g}))?;
            }
            _ => {}
        }
        let mut made: Vec<Value> = Vec::new();
        if input.get("elements").and_then(Value::as_array).is_some_and(|a| a.len() > MAX_ELEMENTS) {
            return Err(format!("a slide takes at most {MAX_ELEMENTS} elements in one call; build the rest with a second call (index = this slide)"));
        }
        for (n, el) in input.get("elements").and_then(Value::as_array).into_iter().flatten().enumerate() {
            let kind = el.get("type").and_then(Value::as_str).unwrap_or("");
            let step = match kind {
                "text" => self.call("add_text_box", el),
                "shape" => self.call("add_shape", el),
                "icon" => self.call("add_icon", el),
                "table" => self.call("add_table", &with_table_size(el)),
                "diagram" => self.call("add_diagram", el),
                "chart" => {
                    let mut c = el.clone();
                    c["type"] = el.get("chart").cloned().unwrap_or_else(|| json!("column"));
                    self.call("add_chart", &c)
                }
                other => Err(format!("`type` must be text, shape, icon, table, chart or diagram, not `{other}`")),
            };
            match step {
                Ok(v) => made.push(json!({"element": n, "type": kind, "id": v.get("id")})),
                Err(e) => return Err(format!("element {n} ({kind}): {e}. Built before it: {made:?}")),
            }
        }
        if let Some(t) = input.get("notes").and_then(Value::as_str) {
            self.run("slide.notes", json!({"text": t}))?;
        }
        if let Some(k) = input.get("transition").and_then(Value::as_str) {
            self.run("transition.set", json!({"kind": k}))?;
        }
        let slide = self.run("slide.inspect", json!({})).map(trim_slide)?;
        Ok(json!({"built": made, "slide": slide}))
    }

    /// The deck's design findings, and the accessibility ones, in one list.
    fn review_deck(&mut self, input: &Value) -> Result<Value, String> {
        let mut found = self.run("review.design", pick(input, &["index"]))?;
        let access = self.run("review.accessibility", json!({}))?;
        if let (Some(list), Some(extra)) = (found.get_mut("findings").and_then(Value::as_array_mut), access.as_array()) {
            let only = input.get("index").and_then(Value::as_u64);
            list.extend(extra.iter().filter(|f| only.is_none_or(|i| f.get("slide").and_then(Value::as_u64) == Some(i))).take(20).cloned());
        }
        Ok(found)
    }

    /// The slide drawn as the audience sees it, for the model to look at.
    fn view(&mut self, input: &Value) -> Result<ToolOutput, String> {
        self.edit("text.exit", json!({}))?;
        let st = self.app.session.active().ok_or("no presentation open")?;
        let index = input.get("index").and_then(Value::as_u64).map_or(st.selection.slide, |i| i as usize);
        if index >= st.doc.slides.len() {
            return Err(format!("there is no slide {index}; the deck has {} (numbered from 0)", st.doc.slides.len()));
        }
        let img = lamina_render::render_slide(&st.doc, index, &lamina_render::RenderOpts { scale: VIEW_SCALE, ..Default::default() });
        let png = img.to_png();
        if png.is_empty() {
            return Err("the slide could not be drawn".into());
        }
        Ok(ToolOutput {
            value: json!({"slide": index, "pixels": [img.width, img.height], "note": "the picture is attached"}),
            images: vec![Image::png(&png)],
        })
    }

    /// The deck's theme, fonts and colours in one go.
    fn set_design(&mut self, input: &Value) -> Result<Value, String> {
        let mut applied: Vec<&str> = Vec::new();
        if let Some(name) = input.get("theme").and_then(Value::as_str) {
            self.edit("design.theme", json!({"name": name}))?;
            applied.push("theme");
        }
        if let Some(i) = input.get("variant").and_then(Value::as_u64) {
            self.run("design.variant", json!({"index": i}))?;
            applied.push("variant");
        }
        match input.get("colors") {
            Some(Value::String(name)) => {
                self.run("design.colors", json!({"name": name}))?;
                applied.push("colors");
            }
            Some(Value::Object(map)) => {
                self.run("design.colors", json!({"colors": map}))?;
                applied.push("colors");
            }
            _ => {}
        }
        match input.get("fonts") {
            Some(Value::String(name)) => {
                self.run("design.fonts", json!({"name": name}))?;
                applied.push("fonts");
            }
            Some(Value::Object(f)) => {
                self.run("design.fonts", Value::Object(f.clone()))?;
                applied.push("fonts");
            }
            _ => {}
        }
        match input.get("background") {
            Some(Value::String(c)) => {
                self.run("design.background", json!({"color": c, "all": true}))?;
                applied.push("background");
            }
            Some(Value::Object(g)) => {
                self.run("design.background", json!({"gradient": g, "all": true}))?;
                applied.push("background");
            }
            _ => {}
        }
        if applied.is_empty() {
            return Err("nothing to change: give at least one of theme, variant, colors, fonts, background".into());
        }
        let deck = self.run("design.themes", json!({})).ok();
        Ok(json!({"applied": applied, "available": deck.map(|d| d.get("colorSchemes").cloned().or_else(|| d.get("colors").cloned()))}))
    }

    fn list_commands(&mut self, query: &str) -> Value {
        let q = query.to_lowercase();
        let found: Vec<Value> = self
            .app
            .session
            .commands()
            .into_iter()
            .filter(|c| !forbidden(c.id))
            .filter(|c| {
                q.is_empty()
                    || c.id.to_lowercase().contains(&q)
                    || c.label.to_lowercase().contains(&q)
                    || c.menu.iter().any(|m| m.to_lowercase().contains(&q))
            })
            .take(MAX_LISTED)
            .map(|c| json!({"id": c.id, "label": c.label, "where": c.menu.join(" › "), "params": c.params, "enabled": c.enabled}))
            .collect();
        json!({"commands": found, "limit": MAX_LISTED})
    }

    /// The deck as the snapshot shows it: every slide's title and layout, and the slide the
    /// person is on in full.
    fn deck(&mut self) -> Result<Value, String> {
        let mut deck = self.run("document.inspect", json!({}))?;
        if let Some(o) = deck.as_object_mut() {
            // The person's own undo labels say nothing about the deck.
            o.remove("undo");
            o.remove("redo");
            if let Some(slides) = o.get_mut("slides").and_then(Value::as_array_mut) {
                let total = slides.len();
                slides.truncate(MAX_SLIDES);
                for s in slides.iter_mut() {
                    if let Some(n) = s.get("notes").and_then(Value::as_str).map(|n| clip(n, NOTES_PREVIEW)) {
                        s["notes"] = json!(n);
                    }
                }
                if total > MAX_SLIDES {
                    o.insert(
                        "slidesNote".into(),
                        json!(format!("Only the first {MAX_SLIDES} of {total} slides are listed. Read the others with read_slide.")),
                    );
                }
            }
            if let Ok(current) = self.run("slide.inspect", json!({})) {
                o.insert("currentSlide".into(), trim_slide(current));
            }
        }
        Ok(deck)
    }
}

impl LaminaHost<'_> {
    fn dispatch(&mut self, tool: &str, input: &Value) -> Result<Value, String> {
        match tool {
            "read_slide" => self.run("slide.inspect", pick(input, &["index"])).map(trim_slide),
            "read_shape" => self.run("shape.inspect", pick(input, &["id"])),
            "go_to_slide" => self.run("slide.go", pick(input, &["index"])),
            "check_accessibility" => self.run("review.accessibility", json!({})),
            "list_commands" => Ok(self.list_commands(input.get("query").and_then(Value::as_str).unwrap_or(""))),
            "add_slide" => self.edit("slide.new", pick(input, &["layout", "title", "body", "at"])),
            "set_text" => {
                id_arg(input, "id")?;
                str_arg(input, "text")?;
                self.edit("text.set", pick(input, &["id", "text", "cell"]))
            }
            "add_text_box" => {
                str_arg(input, "text")?;
                let made = self.edit("insert.textBox", pick(input, &["text", "rect"]))?;
                self.finish(&made, input, true)?;
                Ok(made)
            }
            "add_shape" => {
                let made = self.edit("shape.insert", pick(input, &["preset", "rect", "text"]))?;
                self.finish(&made, input, true)?;
                Ok(made)
            }
            "add_icon" => {
                str_arg(input, "name")?;
                let made = self.edit("insert.icon", pick(input, &["name", "rect"]))?;
                self.finish(&made, input, false)?;
                Ok(made)
            }
            "list_icons" => {
                let q = input.get("query").and_then(Value::as_str).unwrap_or("").to_lowercase();
                let all = self.run("insert.icons", json!({}))?;
                let hit = |i: &Value| {
                    ["name", "label", "category"]
                        .iter()
                        .any(|k| i.get(*k).and_then(Value::as_str).is_some_and(|v| q.is_empty() || v.to_lowercase().contains(&q)))
                };
                let found: Vec<Value> = all.as_array().into_iter().flatten().filter(|i| hit(i)).take(40).cloned().collect();
                Ok(json!({"icons": found}))
            }
            "list_themes" => self.run("design.themes", json!({})),
            "set_design" => self.set_design(input),
            "compose_slide" => self.compose(input),
            "review_deck" => self.review_deck(input),
            "view_slide" => Err("view_slide answers with a picture; it has no text answer".into()),
            "run_commands" => {
                let list = input.get("commands").and_then(Value::as_array).ok_or("`commands` must be a list of {command, params}")?;
                if list.is_empty() || list.len() > MAX_BATCH {
                    return Err(format!("give 1 to {MAX_BATCH} commands"));
                }
                self.edit("text.exit", json!({}))?;
                let mut done: Vec<String> = Vec::new();
                for (n, c) in list.iter().enumerate() {
                    let command = str_arg(c, "command").map_err(|e| format!("command {n}: {e}"))?;
                    if forbidden(command) {
                        return Err(format!("command {n}: `{command}` is not available to the assistant (done before it: {done:?})"));
                    }
                    let params = c.get("params").cloned().unwrap_or_else(|| json!({}));
                    self.run(command, params).map_err(|e| format!("command {n} `{command}`: {e} (done before it: {done:?})"))?;
                    done.push(command.to_string());
                }
                Ok(json!({"ran": done}))
            }
            "style_shapes" => {
                let ids = ids_arg(input)?;
                let steps = shape_steps(input, &ids);
                if steps.is_empty() {
                    return Err("nothing to apply: give at least one of fill, transparency, outline, shadow".into());
                }
                self.edit("text.exit", json!({}))?;
                let applied = self.steps(&ids, steps)?;
                Ok(json!({"ids": ids, "applied": applied}))
            }
            "format_text" => {
                let ids = ids_arg(input)?;
                let steps = text_steps(input)?;
                self.edit("text.exit", json!({}))?;
                let applied = self.steps(&ids, steps)?;
                Ok(json!({"ids": ids, "applied": applied}))
            }
            "move_shapes" => {
                let ids = ids_arg(input)?;
                let mut steps: Vec<(&'static str, Value)> = Vec::new();
                if input.get("x").is_some() || input.get("y").is_some() {
                    let mut p = pick(input, &["x", "y"]);
                    p["ids"] = json!(ids);
                    steps.push(("shape.move", p));
                }
                if input.get("w").is_some() || input.get("h").is_some() {
                    let mut p = pick(input, &["w", "h"]);
                    p["ids"] = json!(ids);
                    steps.push(("shape.resize", p));
                }
                if let Some(deg) = input.get("rotation").and_then(Value::as_f64) {
                    steps.push(("shape.rotate", json!({"deg": deg, "ids": ids})));
                }
                if steps.is_empty() {
                    return Err("nothing to change: give at least one of x, y, w, h, rotation".into());
                }
                self.edit("text.exit", json!({}))?;
                let applied = self.steps(&ids, steps)?;
                Ok(json!({"ids": ids, "applied": applied}))
            }
            "delete_shapes" => {
                let ids = ids_arg(input)?;
                self.edit("edit.delete", json!({"ids": ids}))
            }
            "add_table" => {
                let rows = input.get("rows").and_then(Value::as_u64).ok_or("`rows` must be a number")? as usize;
                let cols = input.get("cols").and_then(Value::as_u64).ok_or("`cols` must be a number")? as usize;
                if rows == 0 || cols == 0 || rows > MAX_ROWS || cols > MAX_COLS {
                    return Err(format!("a table has 1 to {MAX_ROWS} rows and 1 to {MAX_COLS} columns"));
                }
                let made = self.edit("insert.table", pick(input, &["rows", "cols", "rect"]))?;
                let id = made.get("id").and_then(Value::as_i64).ok_or("the table was added but no id came back")?;
                if let Some(style) = input.get("style").and_then(Value::as_str) {
                    self.run("table.style", json!({"style": style, "id": id}))?;
                }
                if input.get("cells").is_some() {
                    // Text sits in the middle of its cell unless the table style says otherwise.
                    self.run("table.cellAlign", json!({"anchor": "middle", "id": id}))?;
                }
                if let Some(grid) = input.get("cells").and_then(Value::as_array) {
                    for (r, row) in grid.iter().take(rows).enumerate() {
                        for (c, cell) in row.as_array().into_iter().flatten().take(cols).enumerate() {
                            let value = match cell {
                                Value::Null => continue,
                                Value::String(s) => s.clone(),
                                other => other.to_string(),
                            };
                            self.run("text.set", json!({"id": id, "text": value, "cell": [r, c]}))?;
                        }
                    }
                }
                Ok(made)
            }
            "add_chart" => {
                let made = self.edit("insert.chart", pick(input, &["type", "categories", "series", "rect"]))?;
                let id = made.get("id").and_then(Value::as_i64).ok_or("the chart was added but no id came back")?;
                let mut options = pick(input, &["title", "legend", "dataLabels"]);
                if let Some(c) = input.get("color").and_then(Value::as_str) {
                    options["textColor"] = json!(c);
                }
                if options.as_object().is_some_and(|o| !o.is_empty()) {
                    options["id"] = json!(id);
                    self.run("chart.options", options)?;
                }
                Ok(made)
            }
            "add_diagram" => {
                let made = self.edit("insert.smartArt", pick(input, &["kind", "items"]))?;
                if let (Some(id), Some(r)) = (made.get("id").and_then(Value::as_i64), input.get("rect").and_then(Value::as_array)) {
                    let n = |i: usize| r.get(i).and_then(Value::as_f64);
                    if let (Some(x), Some(y), Some(w), Some(h)) = (n(0), n(1), n(2), n(3)) {
                        self.run("shape.setBounds", json!({"x": x, "y": y, "w": w, "h": h, "ids": [id]}))?;
                    }
                }
                Ok(made)
            }
            "set_notes" => {
                str_arg(input, "text")?;
                self.edit("slide.notes", pick(input, &["text", "index"]))
            }
            "set_transition" => {
                let set = self.edit("transition.set", pick(input, &["kind", "option", "duration", "index"]))?;
                if input.get("all").and_then(Value::as_bool).unwrap_or(false) {
                    self.run("transition.applyAll", json!({}))?;
                }
                Ok(set)
            }
            "run_command" => {
                let command = str_arg(input, "command")?;
                if forbidden(command) {
                    return Err(format!(
                        "`{command}` is not available to the assistant: files, windows, the slide show and importing files are the person's to handle"
                    ));
                }
                let params = input.get("params").cloned().unwrap_or_else(|| json!({}));
                self.edit(command, params)
            }
            other => Err(format!("there is no tool called `{other}`")),
        }
    }
}

const GUIDE: &str = "Lámina is a presentation app. A presentation is a list of slides (numbered from 0), each laid out from a layout of the theme, and a slide holds shapes: placeholders (title, body), text boxes, shapes, icons, pictures, tables, charts and diagrams, each with an id. Positions and sizes are in points on a slide that is usually 960 × 540, as [x, y, width, height] from the top-left corner (the snapshot gives the real size).\n\
\n\
You make finished, designed presentations, not outlines. Someone who asks for a deck wants slides they could present today: a point of view, real and specific content (figures, names, steps, examples; never lorem ipsum, never \"Click to add text\", never a slide that only restates its title), a visual on most slides, and one design from the first slide to the last. Do not stop at the bare minimum: a title and five bullets on a white slide is not an answer. Work through the whole job yourself without asking what to do next; ask only when the request cannot be understood at all, and say what you assumed.\n\
\n\
How to work. (1) Read the snapshot. A new deck starts with one empty title slide: build into it (compose_slide with index 0 and clear) or delete it, never leave it empty. For an existing deck keep its theme and its look; for a new one choose the design first with set_design: a theme, a palette (give accent1…accent6 as hex colours that suit the subject; one strong colour, one or two supporting, neutrals for the rest) and a heading and a body font. (2) Build each slide with ONE compose_slide call: layout, title, background and every element with its box and style, plus the speaker notes. Many small calls are slow and drift; compose_slide builds the whole slide in one call. Put the headline in `title` (so the slide has a real title) and restyle it with `titleStyle` once, the same on every slide. (3) Look: view_slide shows you the slide as the audience sees it (when you can see pictures), review_deck lists what is wrong (text that does not fit, off the slide, overlapping, too small, low contrast, crowded, empty placeholders). Fix what it names with move_shapes, format_text or compose_slide (index, clear) and look again. Check at least the first slide, a dense one and the last before you say you are done. (4) End with check_accessibility clean and a short message saying what you built.\n\
\n\
Design rules that make a slide look professional. Grid: keep 48 pt margins; the title at the same place and size on every slide (about y 36, height 80, 34–44 pt bold, left-aligned); content in the band y 130 to 490; align left edges and tops, equal gaps (24 pt) between cards, columns of equal width. Type: titles 34–44 pt, subheads 20–26, body 18–24, captions 14; never below 14 pt; at most two font families; a clear step in size and weight between headline and body; left-align paragraphs, centre only short labels. Words: a headline that says the point (\"Revenue grew 24% in Q3\", not \"Revenue\"), at most 4 to 6 lines and about 40 words per slide, one idea per slide; detail goes in the speaker notes. Colour: take colours from the theme (accent1…accent6, tx1, tx2, bg1, bg2) so a theme change restyles everything; one accent for emphasis; text must contrast with what is behind it (4.5:1): white on dark fills, near-black on light; keep tints for card backgrounds. Space: white space is design; do not fill the slide; leave 24 pt of padding inside cards; never let anything touch the edge.\n\
\n\
Patterns, each as one compose_slide. Title slide: dark or accent background, a large title (48–60 pt, bold) and a subtitle (22 pt) left-aligned in the lower left, a short accent bar (a rect 120 × 6) above them, nothing else. Section divider: accent background, big number or word, one line. Cards: three or four rounded rectangles (roundRect, radius 12) of equal size in a row with a light tint fill, an icon on top (add icons with type icon), a bold 22 pt heading and a 16–18 pt sentence. Big number: one stat at 72–96 pt in the accent colour with a 18 pt label under it, two or three of them side by side. Chart slide: the chart on the left two thirds (add chart with a title and data labels) and two or three takeaways on the right, each a bold figure and a sentence. Process or timeline: a diagram (process, cycle, hierarchy) filling the width, or numbered circles joined by a line, each with a label. Comparison: two columns with a heading band each. Table: a styled table (medium2-accent1) with a header row, at most 6 rows. Quote: a very large quotation mark in the accent colour, the quote at 32 pt, the name at 18 pt. Closing: the takeaway in one sentence and the next step. Vary the patterns across the deck; do not repeat the same bullet slide.\n\
\n\
Details that separate good from average: round numbers consistently, label axes and units, one chart type per idea (column to compare, line for time, pie only for 2 to 5 shares), no chart junk; give every picture, chart and diagram a purpose; use icons (list_icons) instead of clip art; set the transition once for the whole deck (fade or push, 400–600 ms) rather than per slide; write speaker notes of 2 to 5 sentences per content slide; keep decorative shapes behind text and below it in the stacking order (add them first).\n\
\n\
Shape ids come from read_slide or from what a tool answers. New shapes land on the current slide. Lámina has hundreds of commands, one for each ribbon button: look one up with list_commands and read its params before running it with run_command, or run several in one go with run_commands. You cannot open, save, close, export or print files, bring in a picture from the disk, or start the slide show.";

impl Host for LaminaHost<'_> {
    fn app_name(&self) -> &str {
        "Lámina"
    }

    fn guide(&self) -> String {
        GUIDE.into()
    }

    fn context(&mut self) -> Result<Value, String> {
        self.deck()
    }

    fn tools(&self) -> Vec<ToolSpec> {
        let rect = "[x, y, width, height] in points from the slide's top-left corner";
        let colour = "A colour: \"#RRGGBB\", or a theme colour such as accent1…accent6, tx1, tx2, bg1, bg2";
        vec![
            tool(
                "read_slide",
                "Read a slide: its layout, background, notes, transition, animations (a count) and every shape with its id, kind, box [x, y, w, h], fill, rotation and text. Without `index` reads the current slide.",
                object(json!({"index": number("Slide number from 0 (default: the current slide)")}), &[]),
                true,
            ),
            tool(
                "read_shape",
                "Everything about one shape: its full formatting and its effective box.",
                object(json!({"id": number("A shape id from read_slide")}), &["id"]),
                true,
            ),
            tool(
                "go_to_slide",
                "Make a slide the current one, which is where new shapes are added. Does not change the deck.",
                object(json!({"index": number("Slide number from 0")}), &["index"]),
                true,
            ),
            tool(
                "check_accessibility",
                "List accessibility problems in the deck: pictures without alternative text, empty titles, low contrast and the like, as {slide, shape, issue}.",
                object(json!({}), &[]),
                true,
            ),
            tool(
                "list_commands",
                "Find Lámina commands by what they do. Searches each command's id, label and ribbon path and says whether it can run now. Returns up to 60.",
                object(json!({"query": text("Words to look for, e.g. \"transition\", \"animation\", \"align\"")}), &[]),
                true,
            ),
            tool(
                "add_slide",
                "Add a slide from a layout and make it the current one. `title` and `body` fill the layout's placeholders (a new line starts a bullet in the body). Returns the slide's id and index.",
                object(
                    json!({
                        "layout": {"type": "string", "enum": ["title", "titleAndContent", "sectionHeader", "twoContent", "comparison", "titleOnly", "blank", "contentWithCaption", "pictureWithCaption"]},
                        "title": text("The slide's title"),
                        "body": text("The body text, one bullet per line"),
                        "at": number("Where to put it, as a slide number from 0 (default: after the current slide)"),
                    }),
                    &[],
                ),
                false,
            ),
            tool(
                "set_text",
                "Replace all the text of a shape (or of one table cell with `cell`), keeping the first run's formatting. A new line starts a new paragraph.",
                object(
                    json!({"id": number("A shape id from read_slide"), "text": text("The new text"), "cell": {"type": "array", "items": {"type": "integer"}, "description": "[row, column] of a table cell, from 0"}}),
                    &["id", "text"],
                ),
                false,
            ),
            tool(
                "add_text_box",
                "Add a text box to the current slide, with any styling. Returns its id.",
                object(
                    with_style(
                        json!({"text": text("The text; a new line starts a paragraph"), "rect": {"type": "array", "items": {"type": "number"}, "description": rect}}),
                    ),
                    &["text"],
                ),
                false,
            ),
            tool(
                "add_shape",
                "Add a shape to the current slide, with optional text and any styling (fill, outline, shadow, text size and colour). Returns its id.",
                object(
                    with_style(json!({
                        "preset": text("rect, roundRect, ellipse, triangle, rightArrow, star5, line, … (list them with run_command shape.presets)"),
                        "rect": {"type": "array", "items": {"type": "number"}, "description": rect},
                        "text": text("Text inside the shape"),
                    })),
                    &["preset", "rect"],
                ),
                false,
            ),
            tool(
                "add_icon",
                "Add an icon (a clean vector symbol) to the current slide. Find names with list_icons. Colour it with `fill`. Returns its id.",
                object(
                    with_style(
                        json!({"name": text("The icon's name from list_icons"), "rect": {"type": "array", "items": {"type": "number"}, "description": rect}}),
                    ),
                    &["name"],
                ),
                false,
            ),
            tool(
                "list_icons",
                "Find icons by name, label or category (e.g. \"chart\", \"people\", \"arrow\", \"security\"). Returns up to 40.",
                object(json!({"query": text("Words to look for")}), &[]),
                true,
            ),
            tool(
                "set_design",
                "Set the deck's design in one call: theme, colour variant, the six accent colours, heading and body fonts, background for every slide. Do this first for a new deck.",
                object(
                    json!({
                        "theme": text("A built-in theme name (see list_themes)"),
                        "variant": number("Colour variant of the theme, 0 to 3"),
                        "colors": {"description": "A colour scheme name, or {dk1, lt1, dk2, lt2, accent1…accent6, hlink: \"#RRGGBB\"}"},
                        "fonts": {"description": "A font scheme name, or {major: heading font, minor: body font}"},
                        "background": {"description": "A colour for every slide's background, or a gradient {stops, kind, angle}"},
                    }),
                    &[],
                ),
                false,
            ),
            tool("list_themes", "The built-in themes, colour schemes and font schemes set_design takes.", object(json!({}), &[]), true),
            tool(
                "compose_slide",
                "Build a whole slide in one call, as one undo step: a new slide (or an existing one with `index`), its background, every element in stacking order (first = at the back), speaker notes and transition. Elements: {type: text, text, rect, …style}, {type: shape, preset, rect, text?, …style}, {type: icon, name, rect, fill}, {type: chart, chart: column|bar|line|pie|doughnut|area|scatter|stackedColumn|radar, categories, series: [{name, values}], title, dataLabels, legend, rect}, {type: table, cells: [[…]], style, rect}, {type: diagram, kind: list|process|cycle|hierarchy|pyramid|matrix, items}. Answers with the slide as it now reads (every shape's id and box).",
                object(
                    json!({
                        "layout": {"type": "string", "enum": ["title", "titleAndContent", "sectionHeader", "twoContent", "comparison", "titleOnly", "blank", "contentWithCaption", "pictureWithCaption"], "description": "Default: titleOnly when there is a title, else blank"},
                        "title": text("The title placeholder's text (use it for the headline: the outline and screen readers need it)"),
                        "titleStyle": {"type": "object", "description": "Restyle the title placeholder: {rect, size, color, bold, font, align, anchor}"},
                        "body": text("The body placeholder's text, one bullet per line"),
                        "at": number("Slide number from 0 to insert at (default: after the current slide)"),
                        "index": number("Work on this existing slide instead of adding one"),
                        "clear": flag("With `index`: remove every shape from the slide first"),
                        "background": {"description": "A colour or a gradient {stops: [[0..1, colour]], kind, angle} for this slide"},
                        "elements": {"type": "array", "description": "What goes on the slide, back to front", "items": {"type": "object", "properties": with_style(json!({
                            "type": {"type": "string", "enum": ["text", "shape", "icon", "chart", "table", "diagram"]},
                            "rect": {"type": "array", "items": {"type": "number"}, "description": rect},
                            "text": text("Text of a text box or shape"),
                            "preset": text("A shape's preset: rect, roundRect, ellipse, …"),
                            "name": text("An icon's name"),
                            "chart": text("A chart's type"),
                            "categories": {"type": "array", "items": {"type": ["string", "number"]}},
                            "series": {"type": "array", "items": {"type": "object"}},
                            "title": text("A chart's title"),
                            "legend": {"type": "string", "enum": ["b", "t", "l", "r"]},
                            "dataLabels": flag("Show chart values"),
                            "cells": {"type": "array", "items": {"type": "array"}},
                            "kind": text("A diagram's kind"),
                            "items": {"type": "array", "items": {"type": "string"}},
                            "style": text("A table style, e.g. medium2-accent1"),
                        })), "required": ["type"]}},
                        "notes": text("Speaker notes"),
                        "transition": text("Transition into this slide: fade, push, wipe, …"),
                    }),
                    &[],
                ),
                false,
            ),
            visual_tool(
                "view_slide",
                "Look at a slide as the audience sees it: returns a picture. Use it to judge spacing, hierarchy, contrast and balance, and after every fix.",
                object(json!({"index": number("Slide number from 0 (default: the current slide)")}), &[]),
            ),
            tool(
                "review_deck",
                "The design check: text that does not fit or was shrunk hard, text too small or low in contrast, shapes off the slide or overlapping, slides carrying too many words, empty placeholders, too many typefaces, plus accessibility problems. Each finding says where and how to fix it.",
                object(json!({"index": number("One slide (default: every slide)")}), &[]),
                true,
            ),
            tool(
                "style_shapes",
                "Fill and outline shapes. `fill` and `outline` take a colour or \"none\"; `outline` can also be {color, width, dash}; `fill` can be a gradient {stops: [[0..1, colour]], kind, angle}; `shadow` is none, outer, inner or perspective.",
                object(
                    json!({
                        "ids": ids_schema("Shape ids from read_slide"),
                        "fill": {"description": colour},
                        "transparency": number("Fill transparency from 0 (opaque) to 1"),
                        "outline": {"description": "A colour, \"none\", or {color, width, dash}"},
                        "shadow": {"type": "string", "enum": ["none", "outer", "inner", "perspective"]},
                    }),
                    &["ids"],
                ),
                false,
            ),
            tool(
                "format_text",
                "Format all the text of shapes: bold, italic, font, size, colour, alignment, vertical anchor, bullets, line spacing.",
                object(
                    json!({
                        "ids": ids_schema("Shape ids from read_slide"),
                        "bold": flag("Bold on or off"),
                        "italic": flag("Italic on or off"),
                        "shadow": flag("Text shadow on or off"),
                        "font": text("Font family"),
                        "size": json!({"type": "number", "minimum": 1, "maximum": 400, "description": "Size in points"}),
                        "color": text(colour),
                        "align": {"type": "string", "enum": ["left", "center", "right", "justify"]},
                        "anchor": {"type": "string", "enum": ["top", "middle", "bottom"]},
                        "bullets": flag("Bullets on or off"),
                        "lineSpacing": number("Line spacing in lines, e.g. 1.0 or 1.5"),
                    }),
                    &["ids"],
                ),
                false,
            ),
            tool(
                "move_shapes",
                "Move, resize or rotate shapes. `x` and `y` set the top-left corner, `w` and `h` the size, `rotation` the angle in degrees; give only what changes.",
                object(
                    json!({
                        "ids": ids_schema("Shape ids from read_slide"),
                        "x": number("Left edge in points"),
                        "y": number("Top edge in points"),
                        "w": number("Width in points"),
                        "h": number("Height in points"),
                        "rotation": number("Angle in degrees"),
                    }),
                    &["ids"],
                ),
                false,
            ),
            tool(
                "delete_shapes",
                "Delete shapes from the current slide.",
                object(json!({"ids": ids_schema("Shape ids from read_slide")}), &["ids"]),
                false,
            ),
            tool(
                "add_table",
                "Add a table to the current slide, optionally filled from `cells` (rows of text, the first row usually the header). Returns its id.",
                object(
                    json!({
                        "rows": number("Number of rows (at most 60)"),
                        "cols": number("Number of columns (at most 20)"),
                        "cells": {"type": "array", "description": "Rows of cell text", "items": {"type": "array", "items": {"type": ["string", "number", "boolean", "null"]}}},
                        "rect": {"type": "array", "items": {"type": "number"}, "description": rect},
                        "style": text("A table style, e.g. \"medium2-accent1\", \"light1-accent2\", \"grid\""),
                    }),
                    &["rows", "cols"],
                ),
                false,
            ),
            tool(
                "add_chart",
                "Add a chart to the current slide from categories and series. Returns its id.",
                object(
                    json!({
                        "type": {"type": "string", "enum": ["column", "bar", "line", "pie", "doughnut", "area", "scatter", "stackedColumn", "radar"]},
                        "categories": {"type": "array", "items": {"type": ["string", "number"]}, "description": "The category labels"},
                        "series": {"type": "array", "description": "One entry per series", "items": {"type": "object", "properties": {"name": {"type": "string"}, "values": {"type": "array", "items": {"type": "number"}}}, "required": ["name", "values"]}},
                        "title": text("Chart title"),
                        "legend": {"type": "string", "enum": ["b", "t", "l", "r"], "description": "Where the legend goes (omit for none)"},
                        "dataLabels": flag("Show the values on the chart"),
                        "rect": {"type": "array", "items": {"type": "number"}, "description": rect},
                    }),
                    &["type", "categories", "series"],
                ),
                false,
            ),
            tool(
                "add_diagram",
                "Add a diagram of text items to the current slide: a list, a process, a cycle, a hierarchy, a pyramid or a matrix. A leading tab on an item makes it a sub-point. Returns its id.",
                object(
                    json!({
                        "kind": {"type": "string", "enum": ["list", "process", "cycle", "hierarchy", "pyramid", "matrix"]},
                        "items": {"type": "array", "items": {"type": "string"}, "description": "The text of each node"},
                        "rect": {"type": "array", "items": {"type": "number"}, "description": rect},
                    }),
                    &["kind", "items"],
                ),
                false,
            ),
            tool(
                "set_notes",
                "Set a slide's speaker notes (replacing them).",
                object(json!({"text": text("The notes"), "index": number("Slide number from 0 (default: the current slide)")}), &["text"]),
                false,
            ),
            tool(
                "set_transition",
                "Set the transition into a slide: none, fade, push, wipe, split, reveal, cut, morph, cover, uncover, flash… (list them with run_command transition.list). `all` applies it to every slide.",
                object(
                    json!({
                        "kind": text("Transition name"),
                        "option": text("Effect option, e.g. a direction"),
                        "duration": number("Length in milliseconds"),
                        "index": number("Slide number from 0 (default: the current slide)"),
                        "all": flag("Apply to every slide"),
                    }),
                    &["kind"],
                ),
                false,
            ),
            tool(
                "run_commands",
                "Run several Lámina commands in order as one undo step, e.g. to restyle many shapes at once. Stops at the first error and says how far it got.",
                object(
                    json!({"commands": {"type": "array", "description": "In order", "items": {"type": "object", "properties": {"command": {"type": "string"}, "params": {"type": "object"}}, "required": ["command"]}}}),
                    &["commands"],
                ),
                false,
            ),
            tool(
                "run_command",
                "Run a Lámina command by id with params, as the ribbon button would on the selection, e.g. animation.add, slide.layout, design.theme, arrange.align or slide.duplicate. Find ids with list_commands. File, window, slide show and import-a-file commands are not available.",
                object(json!({"command": text("The command id"), "params": {"type": "object", "description": "The command's params"}}), &["command"]),
                false,
            ),
        ]
    }

    /// Every tool call is one undo step for the person, however many commands it ran: the
    /// steps it made are folded into the first, which holds the deck as it was before.
    fn call(&mut self, tool: &str, input: &Value) -> Result<Value, String> {
        let start = self.undo_depth();
        let result = self.dispatch(tool, input);
        if let Some(d) = self.app.session.active_mut()
            && d.history.undo.len() > start + 1
        {
            d.history.undo.truncate(start + 1);
        }
        // A call that failed halfway changes nothing: its one step is undone and dropped.
        if result.is_err() && self.undo_depth() > start {
            let _ = self.undo(1);
            if let Some(d) = self.app.session.active_mut() {
                d.history.redo.clear();
            }
        }
        result
    }

    fn call_rich(&mut self, tool: &str, input: &Value) -> Result<ToolOutput, String> {
        if tool == "view_slide" {
            return self.view(input);
        }
        self.call(tool, input).map(ToolOutput::from)
    }

    /// The design check of the whole deck, worded for the model, once it thinks it is done.
    fn review(&mut self) -> Option<String> {
        let found = self.run("review.design", json!({})).ok()?;
        let list = found.get("findings")?.as_array()?;
        if list.is_empty() {
            return None;
        }
        let mut lines: Vec<String> = list
            .iter()
            .take(REVIEW_LINES)
            .map(|f| {
                let at = match (f.get("slide").and_then(Value::as_u64), f.get("shape").and_then(Value::as_i64)) {
                    (Some(sl), Some(sh)) => format!("slide {sl}, shape {sh}"),
                    (Some(sl), None) => format!("slide {sl}"),
                    _ => "the deck".into(),
                };
                let issue = f.get("issue").and_then(Value::as_str).unwrap_or("");
                let fix = f.get("fix").and_then(Value::as_str).unwrap_or("");
                format!("- {at}: {issue}. {fix}.")
            })
            .collect();
        if list.len() > REVIEW_LINES {
            lines.push(format!("- … and {} more; run review_deck for all of them.", list.len() - REVIEW_LINES));
        }
        Some(format!(
            "Design check of the deck found {} problem(s):\n{}\nFix what matters (look with view_slide), then finish.",
            list.len(),
            lines.join("\n")
        ))
    }

    fn describe(&self, tool: &str, input: &Value) -> Option<String> {
        let es = self.lang == Lang::Spanish;
        let say = |spanish: String, english: String| if es { spanish } else { english };
        let arg = |k: &str| input.get(k).and_then(Value::as_str).map(|s| clip(s, PREVIEW));
        let count = |k: &str| input.get(k).and_then(Value::as_array).map_or(0, Vec::len);
        let n = |k: &str| input.get(k).and_then(Value::as_u64);
        Some(match tool {
            "add_slide" => {
                let title = arg("title");
                match title {
                    Some(t) => say(format!("Añadir una diapositiva «{t}»"), format!("Add a slide “{t}”")),
                    None => say("Añadir una diapositiva".into(), "Add a slide".into()),
                }
            }
            "set_text" => {
                let t = arg("text")?;
                say(format!("Cambiar el texto a «{t}»"), format!("Change the text to “{t}”"))
            }
            "add_text_box" => {
                let t = arg("text")?;
                say(format!("Añadir un cuadro de texto «{t}»"), format!("Add a text box “{t}”"))
            }
            "add_shape" => {
                let p = arg("preset")?;
                say(format!("Añadir una forma ({p})"), format!("Add a {p} shape"))
            }
            "style_shapes" => {
                let k = count("ids");
                say(format!("Dar estilo a {k} forma(s)"), format!("Style {k} shape(s)"))
            }
            "format_text" => {
                let k = count("ids");
                say(format!("Dar formato al texto de {k} forma(s)"), format!("Format the text of {k} shape(s)"))
            }
            "move_shapes" => {
                let k = count("ids");
                say(format!("Mover o redimensionar {k} forma(s)"), format!("Move or resize {k} shape(s)"))
            }
            "delete_shapes" => {
                let k = count("ids");
                say(format!("Eliminar {k} forma(s)"), format!("Delete {k} shape(s)"))
            }
            "add_table" => {
                let (r, c) = (n("rows")?, n("cols")?);
                say(format!("Añadir una tabla de {r} × {c}"), format!("Add a {r} × {c} table"))
            }
            "add_chart" => {
                let kind = arg("type")?;
                say(format!("Añadir un gráfico ({kind})"), format!("Add a {kind} chart"))
            }
            "add_diagram" => {
                let kind = arg("kind")?;
                say(format!("Añadir un diagrama ({kind})"), format!("Add a {kind} diagram"))
            }
            "set_notes" => say("Escribir las notas del orador".into(), "Write the speaker notes".into()),
            "add_icon" => {
                let n = arg("name")?;
                say(format!("Añadir el icono «{n}»"), format!("Add the “{n}” icon"))
            }
            "set_design" => {
                let t = arg("theme").map(|t| format!(" «{t}»")).unwrap_or_default();
                say(format!("Cambiar el diseño de la presentación{t}"), format!("Change the deck's design{}", t.replace('«', "“").replace('»', "”")))
            }
            "compose_slide" => {
                let k = count("elements");
                match (arg("title"), input.get("index").is_some()) {
                    (Some(t), false) => say(format!("Crear la diapositiva «{t}» ({k} elementos)"), format!("Build the slide “{t}” ({k} elements)")),
                    (_, true) => say(format!("Rehacer una diapositiva ({k} elementos)"), format!("Rework a slide ({k} elements)")),
                    (None, false) => say(format!("Crear una diapositiva ({k} elementos)"), format!("Build a slide ({k} elements)")),
                }
            }
            "run_commands" => {
                let k = count("commands");
                say(format!("Ejecutar {k} comandos"), format!("Run {k} commands"))
            }
            "set_transition" => {
                let kind = arg("kind")?;
                if input.get("all").and_then(Value::as_bool).unwrap_or(false) {
                    say(format!("Poner la transición «{kind}» a todas las diapositivas"), format!("Set the “{kind}” transition on every slide"))
                } else {
                    say(format!("Poner la transición «{kind}»"), format!("Set the “{kind}” transition"))
                }
            }
            "run_command" => {
                let c = arg("command")?;
                let params = input.get("params").filter(|p| p.as_object().is_some_and(|o| !o.is_empty()));
                let params = params.map(|p| clip(&p.to_string(), PREVIEW)).unwrap_or_default();
                let label = self.app.session.commands().into_iter().find(|x| x.id == c).map(|x| x.label.to_string());
                let name = label.map_or_else(|| c.clone(), |l| format!("{l} ({c})"));
                match (es, params.is_empty()) {
                    (true, true) => format!("Ejecutar {name}"),
                    (true, false) => format!("Ejecutar {name} {params}"),
                    (false, true) => format!("Run {name}"),
                    (false, false) => format!("Run {name} {params}"),
                }
            }
            _ => return None,
        })
    }

    fn suggestions(&self, lang: Lang) -> Vec<String> {
        let s: [&str; 4] = if lang == Lang::Spanish {
            [
                "Crea una presentación de 8 diapositivas sobre el plan de producto del próximo año",
                "Rediseña toda la presentación con un estilo moderno y coherente",
                "Añade una diapositiva de conclusiones con un gráfico",
                "Escribe las notas del orador de cada diapositiva",
            ]
        } else {
            [
                "Create an 8-slide deck on next year's product plan",
                "Redesign the whole deck in a modern, consistent style",
                "Add a closing slide with the key takeaways and a chart",
                "Write speaker notes for every slide",
            ]
        };
        s.iter().map(|s| (*s).to_string()).collect()
    }

    fn undo_depth(&mut self) -> usize {
        self.app.session.active().map_or(0, |d| d.history.undo.len())
    }

    fn undo(&mut self, steps: usize) -> Result<(), String> {
        for _ in 0..steps {
            let before = self.undo_depth();
            self.run("edit.undo", json!({}))?;
            if self.undo_depth() >= before {
                return Err("nothing to undo".into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
