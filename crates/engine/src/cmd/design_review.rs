//! `review.design`: what a careful designer would catch on a slide before showing it. Text that
//! does not fit its box or was shrunk hard to fit, text too small to read from the back of a room,
//! text that is hard to tell from what is behind it, content hanging off the slide or pressed
//! against its edge, things lying on top of each other, slides carrying too many words, empty
//! placeholders and a deck set in too many typefaces.
//!
//! It reads and never changes the deck. Each finding says where it is and what would fix it, so a
//! person, a script or the assistant can act on it.

use std::collections::BTreeSet;

use lamina_color::Rgba;
use lamina_geom::Rect;
use lamina_model::resolve::{self, Ctx};
use lamina_model::text::RunKind;
use lamina_model::{Fill, Presentation, Shape, ShapeKind, Slide};
use serde_json::{Value, json};

use super::{CommandSpec, bad, cmd, has_doc, usize_param};
use crate::{Result, Session};

/// Most findings one answer carries; a deck with more has the same few problems everywhere.
const MAX_FINDINGS: usize = 80;
/// Slides one call looks at.
const MAX_SLIDES: usize = 400;
/// Text smaller than this cannot be read from a distance.
const MIN_POINTS: f64 = 12.0;
/// Shrink-to-fit below this scale means the box holds too much text.
const MIN_SCALE: f64 = 0.75;
/// Text nearer than this to the slide's edge looks cut by a projector or a frame.
const EDGE: f64 = 12.0;
/// Words on one slide before it reads as a document.
const MAX_WORDS: usize = 110;
/// Contrast below this is hard to read (WCAG's floor for large text).
const MIN_CONTRAST: f64 = 3.0;
/// Typefaces a deck can carry before it looks unplanned.
const MAX_FAMILIES: usize = 3;

pub fn specs() -> Vec<CommandSpec> {
    vec![cmd!(
        query "review.design",
        "Check Design",
        ["Review", "Accessibility"],
        None,
        "{index?: one slide (default: every slide)} → {findings: [{slide, shape?, name?, issue, fix}], slides, clean: bool}",
        has_doc,
        design
    )]
}

fn design(s: &mut Session, p: &Value) -> Result<Value> {
    let st = s.doc()?;
    let doc = &st.doc;
    let only = match p.get("index") {
        None | Some(Value::Null) => None,
        Some(_) => Some(usize_param(p, "index").filter(|i| *i < doc.slides.len()).ok_or_else(|| bad("review.design", "no such slide"))?),
    };
    let mut out: Vec<Value> = Vec::new();
    let mut families: BTreeSet<String> = BTreeSet::new();
    let mut looked = 0usize;
    for (i, slide) in doc.slides.iter().enumerate().take(MAX_SLIDES) {
        if only.is_some_and(|o| o != i) || slide.hidden {
            continue;
        }
        looked += 1;
        check_slide(doc, i, slide, &mut out, &mut families);
    }
    if only.is_none() && families.len() > MAX_FAMILIES {
        let list = families.iter().cloned().collect::<Vec<_>>().join(", ");
        out.push(json!({
            "issue": format!("The deck uses {} typefaces ({list})", families.len()),
            "fix": "Keep to the theme's heading and body fonts (design.fonts) and drop the others",
        }));
    }
    let total = out.len();
    out.truncate(MAX_FINDINGS);
    Ok(json!({"findings": out, "total": total, "slides": looked, "clean": total == 0}))
}

/// A top-level shape as the checks see it.
struct Seen<'a> {
    shape: &'a Shape,
    rect: Rect,
    /// Has text that is drawn.
    wordy: bool,
    /// Content a viewer has to read or see whole: text, a table, a chart, a picture.
    content: bool,
}

fn finding(slide: usize, sh: &Shape, issue: String, fix: &str) -> Value {
    json!({"slide": slide, "shape": sh.id, "name": sh.name, "issue": issue, "fix": fix})
}

fn solid(ctx: &Ctx, fill: &Fill, ph: Option<Rgba>) -> Option<Rgba> {
    match fill {
        Fill::Solid { color } => Some(ctx.color(color, ph)),
        Fill::Gradient(g) => g.stops.first().map(|s| ctx.color(&s.color, ph)),
        _ => None,
    }
}

fn has_text(sh: &Shape) -> bool {
    sh.text.as_ref().is_some_and(|t| !t.text().trim().is_empty())
}

fn overlap(a: Rect, b: Rect) -> f64 {
    let w = a.x1.min(b.x1) - a.x0.max(b.x0);
    let h = a.y1.min(b.y1) - a.y0.max(b.y0);
    if w > 0.0 && h > 0.0 { w * h } else { 0.0 }
}

fn area(r: Rect) -> f64 {
    (r.width() * r.height()).max(0.0)
}

fn check_slide(doc: &Presentation, i: usize, slide: &Slide, out: &mut Vec<Value>, families: &mut BTreeSet<String>) {
    let Some(ctx) = Ctx::for_slide(doc, slide) else { return };
    let (sw, sh) = (doc.slide_size.width, doc.slide_size.height);
    if !(sw.is_finite() && sh.is_finite() && sw > 0.0 && sh > 0.0) {
        return;
    }
    let page = Rect::new(0.0, 0.0, sw, sh);
    let background = {
        let (fill, ph) = resolve::background(&ctx, Some(slide));
        solid(&ctx, &fill, ph)
    };
    if slide.title().trim().is_empty() {
        out.push(json!({"slide": i, "issue": "The slide has no title", "fix": "Give it a title (a hidden one still names it in the outline)"}));
    }

    let seen: Vec<Seen<'_>> = slide
        .shapes
        .iter()
        .filter(|s| !s.hidden)
        .map(|s| {
            let x = resolve::xfrm(&ctx, s);
            let wordy = has_text(s);
            let content = wordy || matches!(s.kind, ShapeKind::Table(_) | ShapeKind::Chart(_) | ShapeKind::Picture { .. });
            Seen { shape: s, rect: Rect::new(x.x, x.y, x.x + x.w, x.y + x.h), wordy, content }
        })
        .collect();

    let mut words = 0usize;
    for (z, item) in seen.iter().enumerate() {
        let s = item.shape;
        if s.ph.is_some() && !item.content && matches!(s.kind, ShapeKind::Shape) {
            out.push(finding(i, s, "An empty placeholder".into(), "Fill it or delete it"));
            continue;
        }
        if !item.content {
            continue;
        }
        let r = item.rect;
        if overlap(r, page) <= 0.0 {
            out.push(finding(i, s, "It lies outside the slide".into(), "Move it onto the slide or delete it"));
            continue;
        }
        if r.x0 < -1.0 || r.y0 < -1.0 || r.x1 > sw + 1.0 || r.y1 > sh + 1.0 {
            out.push(finding(
                i,
                s,
                format!("It runs off the slide (box {:.0}, {:.0}, {:.0} × {:.0} on a {sw:.0} × {sh:.0} slide)", r.x0, r.y0, r.width(), r.height()),
                "Move or resize it inside the slide",
            ));
        }
        if !item.wordy {
            continue;
        }
        let Some(body) = &s.text else { continue };
        words += body.text().split_whitespace().count();

        if !matches!(s.kind, ShapeKind::Table(_)) {
            let x = resolve::xfrm(&ctx, s);
            let tr = lamina_render::shape_geometry(s, x.w, x.h).text_rect;
            let l = lamina_text::layout(
                &ctx,
                s,
                body,
                &lamina_text::Opts { rect: tr, fields: &lamina_text::NoFields, prompt_color: None, no_shrink: false },
            );
            let unfilled = resolve::fill(&ctx, s).0.is_none_or(|f| f.is_none());
            if l.overflow {
                out.push(finding(
                    i,
                    s,
                    format!("The text does not fit its box: it needs about {:.0} pt of height and has {:.0}", l.content_height, l.inner.height()),
                    "Shorten the text, make the box taller, or lower the size",
                ));
            } else if l.font_scale < MIN_SCALE {
                out.push(finding(
                    i,
                    s,
                    format!("The text was shrunk to {:.0}% to fit its box", l.font_scale * 100.0),
                    "Shorten the text or split it over two slides",
                ));
            } else if unfilled && (r.x0 < EDGE || r.x1 > sw - EDGE || r.y0 < EDGE || r.y1 > sh - EDGE) && l.content_width > 0.0 {
                // A filled band may bleed to the edge on purpose; loose text may not sit on it.
                let inner = l.inner;
                if x.x + inner.x0 < EDGE || x.y + inner.y0 < EDGE {
                    out.push(finding(i, s, "The text sits against the slide's edge".into(), "Leave a margin of at least 36 pt"));
                }
            }

            let scale = if l.font_scale.is_finite() && l.font_scale > 0.0 { l.font_scale } else { 1.0 };
            let mut smallest = f64::INFINITY;
            let mut weakest = f64::INFINITY;
            let own = resolve::fill(&ctx, s);
            let behind = own.0.as_ref().and_then(|f| solid(&ctx, f, own.1)).or_else(|| backdrop(&ctx, &seen, z)).or(background);
            for para in &body.paragraphs {
                for run in para.runs.iter().filter(|run| run.kind != RunKind::Break && !run.text.trim().is_empty()) {
                    let rp = resolve::run(&ctx, s, para, &run.props);
                    if let Some(size) = rp.size.filter(|v| v.is_finite()) {
                        smallest = smallest.min(size * scale);
                    }
                    if let Some(f) = rp.font.as_deref().filter(|f| !f.starts_with('+') && !f.is_empty()) {
                        families.insert(f.to_string());
                    }
                    if let Some(bg) = behind {
                        weakest = weakest.min(resolve::text_color(&ctx, &rp).contrast(bg));
                    }
                }
            }
            if smallest < MIN_POINTS {
                out.push(finding(i, s, format!("Text at {smallest:.0} pt is too small to read from a distance"), "Use 14 pt or more, and less text"));
            }
            if weakest < MIN_CONTRAST {
                out.push(finding(
                    i,
                    s,
                    format!("The text is hard to tell from what is behind it (contrast {weakest:.1}:1)"),
                    "Use a text colour that contrasts with the fill or background (4.5:1 or more)",
                ));
            }
        }

        // Two things a viewer has to read, one on top of the other.
        for other in seen.iter().skip(z + 1).filter(|o| o.content) {
            let shared = overlap(r, other.rect);
            let smaller = area(r).min(area(other.rect));
            if smaller > 0.0 && shared / smaller > 0.25 && (other.wordy || !matches!(other.shape.kind, ShapeKind::Picture { .. })) {
                out.push(json!({
                    "slide": i,
                    "shape": s.id,
                    "name": s.name,
                    "other": other.shape.id,
                    "issue": format!("It overlaps “{}” (shape {})", other.shape.name, other.shape.id.0),
                    "fix": "Move or resize one of them so they do not cover each other",
                }));
            }
        }
    }
    if words > MAX_WORDS {
        out.push(json!({
            "slide": i,
            "issue": format!("The slide carries {words} words"),
            "fix": "Keep the headline and the few points that matter; move the detail to the speaker notes or another slide",
        }));
    }
}

/// The colour of the nearest filled shape lying under the middle of shape `z`.
fn backdrop(ctx: &Ctx, seen: &[Seen<'_>], z: usize) -> Option<Rgba> {
    let me = seen.get(z)?.rect;
    let (cx, cy) = ((me.x0 + me.x1) / 2.0, (me.y0 + me.y1) / 2.0);
    seen.iter().take(z).rev().find_map(|under| {
        let r = under.rect;
        if cx < r.x0 || cx > r.x1 || cy < r.y0 || cy > r.y1 {
            return None;
        }
        let (fill, ph) = resolve::fill(ctx, under.shape);
        fill.as_ref().and_then(|f| solid(ctx, f, ph))
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::Session;

    fn deck() -> Session {
        let mut s = Session::new();
        s.execute("file.new", &json!({})).unwrap();
        s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
        s
    }

    fn issues(s: &mut Session, index: usize) -> Vec<String> {
        let v = s.execute("review.design", &json!({"index": index})).unwrap();
        v["findings"].as_array().unwrap().iter().map(|f| f["issue"].as_str().unwrap().to_string()).collect()
    }

    fn last(s: &Session) -> usize {
        s.active().unwrap().doc.slides.len() - 1
    }

    #[test]
    fn a_tidy_slide_only_lacks_its_title() {
        let mut s = deck();
        s.execute("insert.textBox", &json!({"rect": [80, 80, 600, 80], "text": "Revenue grew 24%"})).unwrap();
        let i = last(&s);
        let found = issues(&mut s, i);
        assert_eq!(found, vec!["The slide has no title".to_string()], "{found:?}");
    }

    #[test]
    fn text_off_the_slide_and_overlapping_text_are_found() {
        let mut s = deck();
        s.execute("insert.textBox", &json!({"rect": [700, 100, 400, 60], "text": "Hangs off the right edge"})).unwrap();
        s.execute("insert.textBox", &json!({"rect": [100, 300, 300, 60], "text": "First"})).unwrap();
        s.execute("insert.textBox", &json!({"rect": [110, 305, 300, 60], "text": "Second"})).unwrap();
        let i = last(&s);
        let found = issues(&mut s, i);
        assert!(found.iter().any(|f| f.starts_with("It runs off the slide")), "{found:?}");
        assert!(found.iter().any(|f| f.starts_with("It overlaps")), "{found:?}");
    }

    #[test]
    fn text_too_long_for_a_fixed_box_is_found() {
        let mut s = deck();
        let made = s.execute("shape.insert", &json!({"preset": "rect", "rect": [100, 100, 160, 40], "text": "word ".repeat(80)})).unwrap();
        s.execute("edit.select", &json!({"ids": [made["id"]]})).unwrap();
        s.execute("format.autofit", &json!({"mode": "none"})).unwrap();
        let i = last(&s);
        let found = issues(&mut s, i);
        assert!(found.iter().any(|f| f.starts_with("The text does not fit its box")), "{found:?}");
    }

    #[test]
    fn tiny_and_unreadable_text_is_found() {
        let mut s = deck();
        let made = s.execute("shape.insert", &json!({"preset": "rect", "rect": [100, 100, 400, 100], "text": "Fine print"})).unwrap();
        s.execute("shape.fill", &json!({"color": "#101010", "ids": [made["id"]]})).unwrap();
        s.execute("edit.select", &json!({"ids": [made["id"]]})).unwrap();
        s.execute("format.size", &json!({"size": 8})).unwrap();
        s.execute("format.color", &json!({"color": "#202020"})).unwrap();
        let i = last(&s);
        let found = issues(&mut s, i);
        assert!(found.iter().any(|f| f.contains("too small to read")), "{found:?}");
        assert!(found.iter().any(|f| f.contains("hard to tell")), "{found:?}");
    }

    #[test]
    fn text_on_a_dark_card_is_measured_against_the_card() {
        let mut s = deck();
        let card = s.execute("shape.insert", &json!({"preset": "rect", "rect": [80, 80, 500, 300]})).unwrap();
        s.execute("shape.fill", &json!({"color": "#0B1F3A", "ids": [card["id"]]})).unwrap();
        let label = s.execute("insert.textBox", &json!({"rect": [100, 100, 400, 60], "text": "On the card"})).unwrap();
        s.execute("edit.select", &json!({"ids": [label["id"]]})).unwrap();
        s.execute("format.color", &json!({"color": "#FFFFFF"})).unwrap();
        let i = last(&s);
        let found = issues(&mut s, i);
        assert!(!found.iter().any(|f| f.contains("hard to tell")), "white on a dark card reads well: {found:?}");
        s.execute("format.color", &json!({"color": "#0B2040"})).unwrap();
        let found = issues(&mut s, i);
        assert!(found.iter().any(|f| f.contains("hard to tell")), "{found:?}");
    }

    #[test]
    fn a_bad_index_is_an_error_and_the_whole_deck_is_the_default() {
        let mut s = deck();
        assert!(s.execute("review.design", &json!({"index": 99})).is_err());
        assert!(s.execute("review.design", &json!({"index": -1})).is_err());
        let all: Value = s.execute("review.design", &json!({})).unwrap();
        assert_eq!(all["slides"], json!(s.active().unwrap().doc.slides.len()));
        assert_eq!(all["clean"], json!(false));
    }
}
