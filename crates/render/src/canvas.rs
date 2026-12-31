//! Where the renderer draws: into pixels (`vello_cpu`), or into a list of vector operations
//! that the PDF export replays. The methods mirror `vello_cpu::RenderContext`, so the drawing
//! code is the same for both.

use std::sync::Arc;

use kurbo::{Affine, BezPath, Rect, Shape as _, Stroke};
use vello_common::filter_effects::Filter;
use vello_common::mask::Mask;
use vello_common::paint::{ImageSource, PaintType};
use vello_cpu::{PixmapMut, RenderContext, RenderSettings, Resources, peniko};

/// Operations one recording may hold; a slide that needs more is exported as a picture.
const MAX_OPS: usize = 500_000;

/// What a recorded shape is painted with.
#[derive(Clone, Debug)]
pub enum VectorPaint {
    /// Straight (not premultiplied) sRGB and alpha, 0..1.
    Solid([f32; 4]),
    Gradient(peniko::Gradient),
    /// Premultiplied RGBA8 pixels, placed by the paint transform in the shape's space.
    Image {
        rgba: Arc<Vec<u8>>,
        width: u32,
        height: u32,
        x_extend: peniko::Extend,
        y_extend: peniko::Extend,
        alpha: f32,
    },
}

/// One drawing operation. Coordinates are output pixels once `transform` is applied.
#[derive(Clone, Debug)]
pub enum VectorOp {
    Fill {
        path: BezPath,
        even_odd: bool,
        paint: VectorPaint,
        transform: Affine,
        paint_transform: Affine,
    },
    Stroke {
        path: BezPath,
        stroke: Stroke,
        paint: VectorPaint,
        transform: Affine,
        paint_transform: Affine,
    },
    /// A layer until the matching [`VectorOp::Pop`]: clipped to `clip` (path, even-odd, transform),
    /// then composited with `blend` at `opacity`.
    Push {
        clip: Option<(BezPath, bool, Affine)>,
        blend: peniko::Mix,
        opacity: f32,
    },
    Pop,
}

#[derive(Default)]
struct Recorder {
    ops: Vec<VectorOp>,
    depth: usize,
    /// Set when something was drawn that the list cannot express (blur, masks, Porter-Duff).
    unsupported: bool,
    paint: Option<VectorPaint>,
    stroke: Stroke,
    transform: Affine,
    paint_transform: Affine,
    even_odd: bool,
    /// One copy of each picture's pixels, however often it is painted.
    images: Vec<(*const u8, Arc<Vec<u8>>)>,
}

impl Recorder {
    fn push(&mut self, op: VectorOp) {
        if self.ops.len() >= MAX_OPS {
            self.unsupported = true;
        }
        if !self.unsupported {
            self.ops.push(op);
        }
    }

    fn paint(&mut self, paint: PaintType) -> Option<VectorPaint> {
        match paint {
            PaintType::Solid(c) => Some(VectorPaint::Solid(c.components)),
            PaintType::Gradient(g) => Some(VectorPaint::Gradient(g)),
            PaintType::Image(img) => {
                let ImageSource::Pixmap(pm) = img.image else { return None };
                let data = pm.data_as_u8_slice();
                let key = data.as_ptr();
                let rgba = match self.images.iter().find(|(k, v)| *k == key && v.len() == data.len() && v.as_slice() == data) {
                    Some((_, v)) => v.clone(),
                    None => {
                        let v = Arc::new(data.to_vec());
                        self.images.push((key, v.clone()));
                        v
                    }
                };
                Some(VectorPaint::Image {
                    rgba,
                    width: pm.width() as u32,
                    height: pm.height() as u32,
                    x_extend: img.sampler.x_extend,
                    y_extend: img.sampler.y_extend,
                    alpha: img.sampler.alpha,
                })
            }
        }
    }

    fn layer(&mut self, clip: Option<&BezPath>, blend: Option<peniko::BlendMode>, opacity: Option<f32>) {
        let mix = match blend {
            Some(b) if b.compose != peniko::Compose::SrcOver => {
                self.unsupported = true;
                peniko::Mix::Normal
            }
            Some(b) => b.mix,
            None => peniko::Mix::Normal,
        };
        self.depth += 1;
        let clip = clip.map(|p| (p.clone(), self.even_odd, self.transform));
        self.push(VectorOp::Push { clip, blend: mix, opacity: opacity.unwrap_or(1.0).clamp(0.0, 1.0) });
    }

    fn draw(&mut self, path: BezPath, stroked: bool) {
        let Some(paint) = self.paint.clone() else {
            self.unsupported = true;
            return;
        };
        let (transform, paint_transform) = (self.transform, self.paint_transform);
        self.push(if stroked {
            VectorOp::Stroke { path, stroke: self.stroke.clone(), paint, transform, paint_transform }
        } else {
            VectorOp::Fill { path, even_odd: self.even_odd, paint, transform, paint_transform }
        });
    }
}

enum Target {
    Pixels(Box<RenderContext>),
    Vectors(Box<Recorder>),
}

pub(crate) struct Canvas {
    target: Target,
    width: u16,
    height: u16,
}

impl Canvas {
    #[cfg(test)]
    pub(crate) fn new(width: u16, height: u16) -> Self {
        Canvas { target: Target::Pixels(Box::new(RenderContext::new(width, height))), width, height }
    }

    pub(crate) fn new_with(width: u16, height: u16, settings: RenderSettings) -> Self {
        Canvas { target: Target::Pixels(Box::new(RenderContext::new_with(width, height, settings))), width, height }
    }

    /// A canvas that records its drawing instead of rasterising it.
    pub(crate) fn recording(width: u16, height: u16) -> Self {
        let mut r = Recorder { stroke: Stroke::new(1.0), ..Default::default() };
        r.paint = Some(VectorPaint::Solid([0.0, 0.0, 0.0, 1.0]));
        Canvas { target: Target::Vectors(Box::new(r)), width, height }
    }

    /// The recorded operations, unless this canvas draws pixels or met something it cannot record.
    pub(crate) fn into_ops(self) -> Option<Vec<VectorOp>> {
        match self.target {
            Target::Vectors(r) if !r.unsupported && r.depth == 0 => Some(r.ops),
            _ => None,
        }
    }

    pub(crate) fn width(&self) -> u16 {
        self.width
    }

    pub(crate) fn height(&self) -> u16 {
        self.height
    }

    pub(crate) fn set_paint(&mut self, paint: impl Into<PaintType>) {
        match &mut self.target {
            Target::Pixels(c) => c.set_paint(paint),
            Target::Vectors(r) => r.paint = r.paint(paint.into()),
        }
    }

    pub(crate) fn set_transform(&mut self, transform: Affine) {
        match &mut self.target {
            Target::Pixels(c) => c.set_transform(transform),
            Target::Vectors(r) => r.transform = transform,
        }
    }

    pub(crate) fn set_paint_transform(&mut self, transform: Affine) {
        match &mut self.target {
            Target::Pixels(c) => c.set_paint_transform(transform),
            Target::Vectors(r) => r.paint_transform = transform,
        }
    }

    pub(crate) fn reset_paint_transform(&mut self) {
        match &mut self.target {
            Target::Pixels(c) => c.reset_paint_transform(),
            Target::Vectors(r) => r.paint_transform = Affine::IDENTITY,
        }
    }

    pub(crate) fn set_stroke(&mut self, stroke: Stroke) {
        match &mut self.target {
            Target::Pixels(c) => c.set_stroke(stroke),
            Target::Vectors(r) => r.stroke = stroke,
        }
    }

    pub(crate) fn set_fill_rule(&mut self, rule: peniko::Fill) {
        match &mut self.target {
            Target::Pixels(c) => c.set_fill_rule(rule),
            Target::Vectors(r) => r.even_odd = rule == peniko::Fill::EvenOdd,
        }
    }

    pub(crate) fn fill_path(&mut self, path: &BezPath) {
        match &mut self.target {
            Target::Pixels(c) => c.fill_path(path),
            Target::Vectors(r) => r.draw(path.clone(), false),
        }
    }

    pub(crate) fn fill_rect(&mut self, rect: &Rect) {
        match &mut self.target {
            Target::Pixels(c) => c.fill_rect(rect),
            Target::Vectors(r) => r.draw(rect.to_path(0.1), false),
        }
    }

    pub(crate) fn stroke_path(&mut self, path: &BezPath) {
        match &mut self.target {
            Target::Pixels(c) => c.stroke_path(path),
            Target::Vectors(r) => r.draw(path.clone(), true),
        }
    }

    pub(crate) fn push_layer(
        &mut self,
        clip: Option<&BezPath>,
        blend: Option<peniko::BlendMode>,
        opacity: Option<f32>,
        mask: Option<Mask>,
        filter: Option<Filter>,
    ) {
        match &mut self.target {
            Target::Pixels(c) => c.push_layer(clip, blend, opacity, mask, filter),
            Target::Vectors(r) => {
                r.unsupported |= mask.is_some() || filter.is_some();
                r.layer(clip, blend, opacity);
            }
        }
    }

    pub(crate) fn push_clip_layer(&mut self, path: &BezPath) {
        match &mut self.target {
            Target::Pixels(c) => c.push_clip_layer(path),
            Target::Vectors(r) => r.layer(Some(path), None, None),
        }
    }

    pub(crate) fn push_blend_layer(&mut self, blend: peniko::BlendMode) {
        match &mut self.target {
            Target::Pixels(c) => c.push_blend_layer(blend),
            Target::Vectors(r) => r.layer(None, Some(blend), None),
        }
    }

    pub(crate) fn pop_layer(&mut self) {
        match &mut self.target {
            Target::Pixels(c) => c.pop_layer(),
            Target::Vectors(r) => match r.depth.checked_sub(1) {
                Some(d) => {
                    r.depth = d;
                    r.push(VectorOp::Pop);
                }
                None => r.unsupported = true,
            },
        }
    }

    pub(crate) fn flush(&mut self) {
        if let Target::Pixels(c) = &mut self.target {
            c.flush();
        }
    }

    /// Rasterise into `pixmap`. A recording canvas draws nothing.
    pub(crate) fn render(&mut self, pixmap: PixmapMut<'_>, resources: &mut Resources) {
        if let Target::Pixels(c) = &mut self.target {
            c.render(pixmap, resources);
        }
    }
}
