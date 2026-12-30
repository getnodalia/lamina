//! Replays the renderer's vector operations on a PDF page.

use std::collections::HashMap;
use std::sync::Arc;

use kurbo::{Affine, BezPath, Rect, Shape as _};
use lamina_render::{VectorOp, VectorPaint};
use nodalia_pdf::write::backend as krilla;

use krilla::blend::BlendMode;
use krilla::color::rgb;
use krilla::geom::Size;
use krilla::image::Image;
use krilla::num::NormalizedF32;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, LinearGradient, Paint, RadialGradient, SpreadMethod, Stop, Stroke, StrokeDash};
use krilla::surface::Surface;
use kurbo::{Cap, Join};
use lamina_render::peniko::{Extend, Gradient, GradientKind, Mix};

use super::{straight, tf, to_path};

/// Most copies of a tiled picture drawn for one shape.
const MAX_TILES: f64 = 1024.0;

/// Whether every operation can be written as PDF. Otherwise the slide is exported as a picture.
pub(crate) fn drawable(ops: &[VectorOp]) -> bool {
    ops.iter().all(|op| match op {
        VectorOp::Fill { path, paint, transform, paint_transform, .. } => {
            finite(*transform) && finite(*paint_transform) && supported(paint, path, *paint_transform)
        }
        VectorOp::Stroke { paint, transform, paint_transform, .. } => {
            finite(*transform)
                && finite(*paint_transform)
                && !matches!(paint, VectorPaint::Image { .. })
                && supported(paint, &BezPath::new(), *paint_transform)
        }
        VectorOp::Push { .. } | VectorOp::Pop => true,
    })
}

fn finite(a: Affine) -> bool {
    a.as_coeffs().iter().all(|c| c.is_finite())
}

fn supported(paint: &VectorPaint, path: &BezPath, paint_transform: Affine) -> bool {
    match paint {
        VectorPaint::Solid(_) => true,
        VectorPaint::Gradient(g) => {
            !g.stops.is_empty()
                && match g.kind {
                    GradientKind::Linear(_) => true,
                    GradientKind::Radial(_) => g.extend == Extend::Pad,
                    GradientKind::Sweep(_) => false,
                }
        }
        VectorPaint::Image { width, height, x_extend, y_extend, .. } => {
            if *width == 0 || *height == 0 {
                return false;
            }
            if *x_extend == Extend::Pad && *y_extend == Extend::Pad {
                return true;
            }
            tiles(path, paint_transform, *width, *height, *x_extend, *y_extend).is_some()
        }
    }
}

/// The range of tile columns and rows covering `path`, or `None` when there are too many.
fn tiles(path: &BezPath, paint_transform: Affine, width: u32, height: u32, x: Extend, y: Extend) -> Option<[i32; 4]> {
    if paint_transform.determinant().abs() < 1e-12 {
        return None;
    }
    let b: Rect = (paint_transform.inverse() * path).bounding_box();
    let range = |lo: f64, hi: f64, size: u32, extend: Extend| {
        if extend == Extend::Pad {
            (0.0, 0.0)
        } else {
            ((lo / size as f64).floor(), ((hi / size as f64).ceil() - 1.0).max((lo / size as f64).floor()))
        }
    };
    let (x0, x1) = range(b.x0, b.x1, width, x);
    let (y0, y1) = range(b.y0, b.y1, height, y);
    let count = (x1 - x0 + 1.0) * (y1 - y0 + 1.0);
    let in_range = [x0, x1, y0, y1].iter().all(|v| v.abs() <= 1e6);
    (count <= MAX_TILES && in_range).then_some([x0 as i32, x1 as i32, y0 as i32, y1 as i32])
}

fn opacity(a: f32) -> NormalizedF32 {
    NormalizedF32::new(a.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE)
}

fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn stops(g: &Gradient) -> Vec<Stop> {
    let mut last = 0.0f32;
    g.stops
        .iter()
        .map(|s| {
            let c = s.color.to_alpha_color::<lamina_render::peniko::color::Srgb>().components;
            // Offsets must not go backwards.
            last = s.offset.clamp(last, 1.0);
            Stop { offset: opacity(last), color: rgb::Color::new(byte(c[0]), byte(c[1]), byte(c[2])).into(), opacity: opacity(c[3]) }
        })
        .collect()
}

/// The paint and its opacity for a solid or gradient fill. Pictures are drawn separately.
fn paint_of(paint: &VectorPaint, paint_transform: Affine) -> Option<(Paint, NormalizedF32)> {
    match paint {
        VectorPaint::Solid(c) => Some((rgb::Color::new(byte(c[0]), byte(c[1]), byte(c[2])).into(), opacity(c[3]))),
        VectorPaint::Gradient(g) => {
            let spread_method = match g.extend {
                Extend::Pad => SpreadMethod::Pad,
                Extend::Reflect => SpreadMethod::Reflect,
                Extend::Repeat => SpreadMethod::Repeat,
            };
            let transform = tf(paint_transform);
            let paint: Paint = match g.kind {
                GradientKind::Linear(l) => LinearGradient {
                    x1: l.start.x as f32,
                    y1: l.start.y as f32,
                    x2: l.end.x as f32,
                    y2: l.end.y as f32,
                    transform,
                    spread_method,
                    stops: stops(g),
                    anti_alias: false,
                }
                .into(),
                GradientKind::Radial(r) => RadialGradient {
                    fx: r.start_center.x as f32,
                    fy: r.start_center.y as f32,
                    fr: r.start_radius,
                    cx: r.end_center.x as f32,
                    cy: r.end_center.y as f32,
                    cr: r.end_radius,
                    transform,
                    spread_method,
                    stops: stops(g),
                    anti_alias: false,
                }
                .into(),
                GradientKind::Sweep(_) => return None,
            };
            Some((paint, NormalizedF32::ONE))
        }
        VectorPaint::Image { .. } => None,
    }
}

fn stroke_of(s: &kurbo::Stroke, paint: Paint, opacity: NormalizedF32) -> Stroke {
    let dash =
        (!s.dash_pattern.is_empty()).then(|| StrokeDash { array: s.dash_pattern.iter().map(|d| *d as f32).collect(), offset: s.dash_offset as f32 });
    Stroke {
        paint,
        width: s.width as f32,
        miter_limit: s.miter_limit as f32,
        line_cap: match s.start_cap {
            Cap::Butt => LineCap::Butt,
            Cap::Round => LineCap::Round,
            Cap::Square => LineCap::Square,
        },
        line_join: match s.join {
            Join::Bevel => LineJoin::Bevel,
            Join::Miter => LineJoin::Miter,
            Join::Round => LineJoin::Round,
        },
        opacity,
        dash,
    }
}

fn blend_of(mix: Mix) -> Option<BlendMode> {
    Some(match mix {
        Mix::Normal => return None,
        Mix::Multiply => BlendMode::Multiply,
        Mix::Screen => BlendMode::Screen,
        Mix::Overlay => BlendMode::Overlay,
        Mix::Darken => BlendMode::Darken,
        Mix::Lighten => BlendMode::Lighten,
        Mix::ColorDodge => BlendMode::ColorDodge,
        Mix::ColorBurn => BlendMode::ColorBurn,
        Mix::HardLight => BlendMode::HardLight,
        Mix::SoftLight => BlendMode::SoftLight,
        Mix::Difference => BlendMode::Difference,
        Mix::Exclusion => BlendMode::Exclusion,
        Mix::Hue => BlendMode::Hue,
        Mix::Saturation => BlendMode::Saturation,
        Mix::Color => BlendMode::Color,
        Mix::Luminosity => BlendMode::Luminosity,
    })
}

/// Draw `ops` on `s`, in the operations' own (pixel) coordinates. Check [`drawable`] first.
pub(crate) fn draw(s: &mut Surface, ops: &[VectorOp]) {
    let mut images: HashMap<*const u8, Image> = HashMap::new();
    // How many surface pushes each open layer took.
    let mut layers: Vec<usize> = Vec::new();
    for op in ops {
        match op {
            VectorOp::Push { clip, blend, opacity: alpha } => {
                let mut pushed = 0;
                if let Some(mode) = blend_of(*blend) {
                    s.push_blend_mode(mode);
                    pushed += 1;
                }
                if let Some((path, even_odd, transform)) = clip {
                    match to_path(&(*transform * path)) {
                        Some(p) => s.push_clip_path(&p, &rule(*even_odd)),
                        // An empty clip hides everything.
                        None => s.push_opacity(NormalizedF32::ZERO),
                    }
                    pushed += 1;
                }
                if *alpha < 1.0 {
                    s.push_opacity(opacity(*alpha));
                    pushed += 1;
                } else if blend_of(*blend).is_some() {
                    s.push_isolated();
                    pushed += 1;
                }
                layers.push(pushed);
            }
            VectorOp::Pop => {
                for _ in 0..layers.pop().unwrap_or(0) {
                    s.pop();
                }
            }
            VectorOp::Fill { path, even_odd, paint, transform, paint_transform } => {
                let Some(p) = to_path(path) else { continue };
                s.push_transform(&tf(*transform));
                if let VectorPaint::Image { rgba, width, height, x_extend, y_extend, alpha } = paint {
                    s.push_clip_path(&p, &rule(*even_odd));
                    let image = images.entry(Arc::as_ptr(rgba).cast()).or_insert_with(|| picture(rgba, *width, *height));
                    draw_picture(s, image, path, *paint_transform, (*width, *height), (*x_extend, *y_extend), *alpha);
                    s.pop();
                } else if let Some((paint, a)) = paint_of(paint, *paint_transform) {
                    s.set_stroke(None);
                    s.set_fill(Some(Fill { paint, opacity: a, rule: rule(*even_odd) }));
                    s.draw_path(&p);
                    s.set_fill(None);
                }
                s.pop();
            }
            VectorOp::Stroke { path, stroke, paint, transform, paint_transform } => {
                // A zero width draws nothing here, but the thinnest line in PDF.
                if stroke.width <= 0.0 {
                    continue;
                }
                let (Some(p), Some((paint, a))) = (to_path(path), paint_of(paint, *paint_transform)) else { continue };
                s.push_transform(&tf(*transform));
                s.set_fill(None);
                s.set_stroke(Some(stroke_of(stroke, paint, a)));
                s.draw_path(&p);
                s.set_stroke(None);
                s.pop();
            }
        }
    }
}

fn rule(even_odd: bool) -> FillRule {
    if even_odd { FillRule::EvenOdd } else { FillRule::NonZero }
}

fn picture(rgba: &[u8], width: u32, height: u32) -> Image {
    let mut data = rgba.to_vec();
    straight(&mut data);
    Image::from_rgba8(data, width, height)
}

fn draw_picture(s: &mut Surface, image: &Image, path: &BezPath, paint_transform: Affine, size: (u32, u32), extend: (Extend, Extend), alpha: f32) {
    let (w, h) = (size.0 as f64, size.1 as f64);
    let Some(area) = Size::from_wh(size.0 as f32, size.1 as f32) else { return };
    let range = if extend == (Extend::Pad, Extend::Pad) { Some([0; 4]) } else { tiles(path, paint_transform, size.0, size.1, extend.0, extend.1) };
    let Some([x0, x1, y0, y1]) = range else { return };
    s.push_transform(&tf(paint_transform));
    s.push_opacity(opacity(alpha));
    for j in y0..=y1 {
        for i in x0..=x1 {
            // A reflected extend mirrors every other tile.
            let (fx, fy) = (extend.0 == Extend::Reflect && i % 2 != 0, extend.1 == Extend::Reflect && j % 2 != 0);
            let at = Affine::translate(((i + i32::from(fx)) as f64 * w, (j + i32::from(fy)) as f64 * h))
                * Affine::scale_non_uniform(if fx { -1.0 } else { 1.0 }, if fy { -1.0 } else { 1.0 });
            s.push_transform(&tf(at));
            s.draw_image(image.clone(), area);
            s.pop();
        }
    }
    s.pop();
    s.pop();
}
