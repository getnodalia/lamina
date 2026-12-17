//! Designs: each built-in theme is more than a palette. A [`Look`] gives it a personality of its
//! own: a background, decorative shapes on the slide master and the title and section layouts, the
//! place and style of the titles, and the content area. Applying a design (Design ▸ Themes) rebuilds
//! the master with it, so the slides change layout, background and artwork, not only colours.
//!
//! Everything is drawn from preset shapes in theme colours (never fixed RGB), so colour variants
//! and the dark variant recolour the artwork with the rest. The artwork is original to Lámina.

use lamina_color::{ColorTransform as T, SchemeSlot as S};
use lamina_geom::{Size, Xfrm};

use crate::style::{ColorRef, Fill, Line};
use crate::text::{Align, Anchor, Caps, LevelStyle, ParaProps, RunProps};
use crate::{Background, Geom, Layout, LayoutType, Master, PhType, Shape, ShapeId};

/// How a decoration's colour is derived from its theme slot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    Plain,
    /// Lighter by this many percent (towards white).
    Tint(i32),
    /// Darker by this many percent.
    Shade(i32),
    /// Opacity in percent.
    Alpha(i32),
}

/// A decorative preset shape in slide points on the 960 × 540 canvas (scaled to the slide).
#[derive(Clone, Debug, PartialEq)]
pub struct Deco {
    pub preset: &'static str,
    pub rect: [f64; 4],
    pub slot: S,
    pub tone: Tone,
    /// Outline only, with this width in points.
    pub outline: Option<f64>,
    pub flip_h: bool,
    pub flip_v: bool,
}

impl Deco {
    fn new(preset: &'static str, rect: [f64; 4], slot: S, tone: Tone) -> Self {
        Deco { preset, rect, slot, tone, outline: None, flip_h: false, flip_v: false }
    }
    fn flip(mut self, h: bool, v: bool) -> Self {
        self.flip_h = h;
        self.flip_v = v;
        self
    }
    fn stroke(mut self, w: f64) -> Self {
        self.outline = Some(w);
        self
    }
    pub fn color(&self) -> ColorRef {
        let c = ColorRef::scheme(self.slot);
        match self.tone {
            Tone::Plain => c,
            Tone::Tint(p) => c.with(T::LumMod((100 - p.clamp(0, 100)) * 1000)).with(T::LumOff(p.clamp(0, 100) * 1000)),
            Tone::Shade(p) => c.with(T::LumMod((100 - p.clamp(0, 100)) * 1000)),
            Tone::Alpha(p) => c.with(T::Alpha(p.clamp(0, 100) * 1000)),
        }
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64, slot: S, tone: Tone) -> Deco {
    Deco::new("rect", [x, y, w, h], slot, tone)
}
fn oval(x: f64, y: f64, w: f64, h: f64, slot: S, tone: Tone) -> Deco {
    Deco::new("ellipse", [x, y, w, h], slot, tone)
}
fn shape(preset: &'static str, x: f64, y: f64, w: f64, h: f64, slot: S, tone: Tone) -> Deco {
    Deco::new(preset, [x, y, w, h], slot, tone)
}

/// The title or section page of a design.
#[derive(Clone, Debug)]
pub struct Page {
    /// Light and dark swapped on this layout (dark title slides on a light theme).
    pub inverse: bool,
    pub bg: Option<(S, Tone)>,
    pub deco: Vec<Deco>,
    pub title: [f64; 4],
    pub sub: [f64; 4],
    pub align: Align,
    pub anchor: Anchor,
    pub size: f64,
}

/// A design's personality.
#[derive(Clone, Debug)]
pub struct Look {
    pub bg: Option<(S, Tone)>,
    pub deco: Vec<Deco>,
    pub title: [f64; 4],
    pub body: [f64; 4],
    pub title_align: Align,
    pub title_anchor: Anchor,
    pub title_size: f64,
    pub title_slot: S,
    pub title_bold: bool,
    pub caps: bool,
    pub cover: Page,
    pub section: Page,
}

const STD_TITLE: [f64; 4] = [60.0, 29.0, 840.0, 104.0];
const STD_BODY: [f64; 4] = [60.0, 144.0, 840.0, 343.0];

fn look(deco: Vec<Deco>, cover: Page, section: Page) -> Look {
    Look {
        bg: None,
        deco,
        title: STD_TITLE,
        body: STD_BODY,
        title_align: Align::Left,
        title_anchor: Anchor::Middle,
        title_size: 40.0,
        title_slot: S::Tx1,
        title_bold: true,
        caps: false,
        cover,
        section,
    }
}

fn page(inverse: bool, deco: Vec<Deco>, title: [f64; 4], sub: [f64; 4], align: Align, size: f64) -> Page {
    Page { inverse, bg: None, deco, title, sub, align, anchor: Anchor::Bottom, size }
}

use S::{Accent1 as A1, Accent2 as A2, Accent3 as A3, Accent4 as A4, Accent5 as A5, Accent6 as A6, Bg1, Bg2, Dk2, Lt1, Tx1};
use Tone::{Alpha, Plain, Tint};

/// The look of a built-in theme by name; `None` for the classic Lámina design and for any theme
/// that is not ours.
#[allow(clippy::too_many_lines)]
pub fn look_for(name: &str) -> Option<Look> {
    let l = match name {
        "Harbor" => {
            let band = vec![rect(0.0, 0.0, 960.0, 118.0, Dk2, Plain), rect(0.0, 118.0, 960.0, 6.0, A2, Plain)];
            let mut l = look(
                band,
                page(
                    true,
                    vec![
                        oval(600.0, 40.0, 520.0, 520.0, A1, Alpha(40)),
                        oval(720.0, 250.0, 380.0, 380.0, A2, Alpha(45)),
                        oval(520.0, 390.0, 190.0, 190.0, A3, Alpha(55)),
                        rect(70.0, 318.0, 120.0, 6.0, A2, Plain),
                    ],
                    [70.0, 120.0, 560.0, 190.0],
                    [70.0, 338.0, 520.0, 90.0],
                    Align::Left,
                    50.0,
                ),
                page(
                    true,
                    vec![oval(640.0, 120.0, 460.0, 460.0, A1, Alpha(40)), rect(70.0, 300.0, 90.0, 6.0, A2, Plain)],
                    [70.0, 110.0, 560.0, 180.0],
                    [70.0, 320.0, 520.0, 90.0],
                    Align::Left,
                    46.0,
                ),
            );
            l.title = [48.0, 14.0, 864.0, 94.0];
            l.body = [60.0, 150.0, 840.0, 337.0];
            l.title_slot = Bg1;
            l.title_size = 34.0;
            l
        }
        "Ember" => {
            let mut l = look(
                vec![
                    shape("rtTriangle", 700.0, 0.0, 260.0, 190.0, A1, Plain).flip(true, true),
                    shape("rtTriangle", 830.0, 0.0, 130.0, 95.0, A2, Plain).flip(true, true),
                    rect(0.0, 528.0, 960.0, 12.0, A1, Plain),
                ],
                page(
                    true,
                    vec![
                        shape("rtTriangle", 480.0, 0.0, 480.0, 540.0, A1, Alpha(90)).flip(true, true),
                        shape("rtTriangle", 700.0, 190.0, 260.0, 350.0, A2, Plain).flip(true, true),
                        rect(70.0, 330.0, 100.0, 7.0, A2, Plain),
                    ],
                    [70.0, 110.0, 520.0, 210.0],
                    [70.0, 350.0, 480.0, 80.0],
                    Align::Left,
                    54.0,
                ),
                page(
                    true,
                    vec![shape("rtTriangle", 560.0, 0.0, 400.0, 360.0, A1, Alpha(90)).flip(true, true), rect(70.0, 330.0, 80.0, 7.0, A2, Plain)],
                    [70.0, 90.0, 480.0, 230.0],
                    [70.0, 352.0, 480.0, 80.0],
                    Align::Left,
                    48.0,
                ),
            );
            l.title = [60.0, 34.0, 700.0, 100.0];
            l.body = [60.0, 150.0, 840.0, 337.0];
            l.title_slot = Dk2;
            l
        }
        "Meadow" => {
            let mut l = look(
                vec![
                    rect(0.0, 0.0, 960.0, 540.0, Bg2, Plain),
                    oval(-90.0, 400.0, 260.0, 260.0, A3, Alpha(55)),
                    oval(-30.0, 450.0, 190.0, 190.0, A1, Alpha(70)),
                    oval(120.0, 480.0, 110.0, 110.0, A2, Alpha(70)),
                    oval(820.0, -60.0, 200.0, 200.0, A1, Alpha(35)),
                ],
                page(
                    false,
                    vec![
                        rect(0.0, 0.0, 960.0, 540.0, Bg2, Plain),
                        oval(-120.0, 280.0, 560.0, 560.0, A3, Alpha(55)),
                        oval(40.0, 380.0, 380.0, 380.0, A1, Alpha(70)),
                        oval(560.0, 360.0, 240.0, 240.0, A2, Alpha(65)),
                        oval(780.0, -80.0, 300.0, 300.0, A1, Alpha(35)),
                    ],
                    [110.0, 80.0, 740.0, 170.0],
                    [110.0, 260.0, 740.0, 80.0],
                    Align::Center,
                    56.0,
                ),
                page(
                    false,
                    vec![
                        rect(0.0, 0.0, 960.0, 540.0, Bg2, Plain),
                        oval(-120.0, 280.0, 460.0, 460.0, A1, Alpha(60)),
                        oval(700.0, -120.0, 360.0, 360.0, A3, Alpha(45)),
                    ],
                    [110.0, 120.0, 740.0, 170.0],
                    [110.0, 300.0, 740.0, 80.0],
                    Align::Center,
                    50.0,
                ),
            );
            l.title = [110.0, 34.0, 740.0, 96.0];
            l.body = [110.0, 146.0, 740.0, 340.0];
            l.title_align = Align::Center;
            l.title_slot = Dk2;
            l
        }
        "Nocturne" => {
            let mut l = look(
                vec![
                    oval(760.0, -200.0, 460.0, 460.0, A1, Alpha(18)),
                    rect(60.0, 136.0, 90.0, 4.0, A2, Plain),
                    rect(0.0, 536.0, 960.0, 4.0, A1, Plain),
                ],
                page(
                    false,
                    vec![
                        oval(480.0, -60.0, 640.0, 640.0, A1, Alpha(20)).stroke(1.5),
                        oval(560.0, 20.0, 480.0, 480.0, A2, Alpha(30)).stroke(1.5),
                        oval(640.0, 100.0, 320.0, 320.0, A3, Alpha(60)).stroke(1.5),
                        oval(745.0, 205.0, 110.0, 110.0, A1, Plain),
                        rect(80.0, 322.0, 90.0, 4.0, A2, Plain),
                    ],
                    [80.0, 120.0, 520.0, 190.0],
                    [80.0, 342.0, 480.0, 80.0],
                    Align::Left,
                    52.0,
                ),
                page(
                    false,
                    vec![
                        oval(560.0, 40.0, 520.0, 520.0, A1, Alpha(25)).stroke(1.5),
                        oval(660.0, 140.0, 320.0, 320.0, A3, Alpha(45)).stroke(1.5),
                        rect(80.0, 306.0, 70.0, 4.0, A2, Plain),
                    ],
                    [80.0, 100.0, 520.0, 190.0],
                    [80.0, 326.0, 480.0, 80.0],
                    Align::Left,
                    48.0,
                ),
            );
            l.title_size = 38.0;
            l
        }
        "Paper" => {
            let rules = vec![
                rect(60.0, 24.0, 840.0, 1.5, Tx1, Plain),
                rect(60.0, 140.0, 840.0, 0.75, Tx1, Tint(40)),
                rect(60.0, 508.0, 840.0, 0.75, Tx1, Tint(40)),
            ];
            let mut l = look(
                rules,
                page(
                    false,
                    vec![
                        rect(60.0, 60.0, 840.0, 3.0, Tx1, Plain),
                        rect(60.0, 70.0, 840.0, 0.75, Tx1, Plain),
                        rect(60.0, 470.0, 840.0, 0.75, Tx1, Plain),
                        rect(60.0, 478.0, 840.0, 3.0, Tx1, Plain),
                    ],
                    [100.0, 120.0, 760.0, 180.0],
                    [100.0, 316.0, 760.0, 90.0],
                    Align::Center,
                    54.0,
                ),
                page(
                    false,
                    vec![rect(380.0, 232.0, 200.0, 1.5, Tx1, Plain)],
                    [100.0, 90.0, 760.0, 130.0],
                    [100.0, 252.0, 760.0, 80.0],
                    Align::Center,
                    44.0,
                ),
            );
            l.title = [60.0, 32.0, 840.0, 100.0];
            l.title_bold = false;
            l.title_align = Align::Center;
            l.title_size = 38.0;
            l
        }
        "Coral Reef" => {
            let mut l = look(
                vec![
                    oval(760.0, -70.0, 220.0, 220.0, A1, Alpha(80)),
                    oval(690.0, -30.0, 110.0, 110.0, A3, Alpha(80)),
                    oval(880.0, 120.0, 130.0, 130.0, A4, Alpha(70)),
                    oval(-40.0, 470.0, 140.0, 140.0, A3, Alpha(60)),
                    oval(80.0, 500.0, 70.0, 70.0, A1, Alpha(70)),
                ],
                page(
                    true,
                    vec![
                        oval(560.0, -100.0, 480.0, 480.0, A1, Alpha(85)),
                        oval(500.0, 250.0, 320.0, 320.0, A3, Alpha(75)),
                        oval(780.0, 300.0, 250.0, 250.0, A4, Alpha(75)),
                        oval(440.0, 60.0, 110.0, 110.0, A5, Alpha(80)),
                    ],
                    [70.0, 120.0, 500.0, 200.0],
                    [70.0, 340.0, 440.0, 90.0],
                    Align::Left,
                    52.0,
                ),
                page(
                    true,
                    vec![oval(640.0, -60.0, 420.0, 420.0, A1, Alpha(80)), oval(560.0, 300.0, 260.0, 260.0, A3, Alpha(70))],
                    [70.0, 110.0, 520.0, 190.0],
                    [70.0, 320.0, 460.0, 90.0],
                    Align::Left,
                    48.0,
                ),
            );
            l.title = [60.0, 34.0, 640.0, 100.0];
            l.title_slot = Dk2;
            l
        }
        "Slate" => {
            let mut l = look(
                vec![rect(0.0, 0.0, 44.0, 540.0, Dk2, Plain), rect(44.0, 0.0, 6.0, 540.0, A1, Plain)],
                page(
                    true,
                    vec![
                        rect(0.0, 0.0, 330.0, 540.0, A1, Plain),
                        rect(330.0, 0.0, 8.0, 540.0, A2, Plain),
                        oval(60.0, 90.0, 210.0, 210.0, Lt1, Alpha(18)),
                        oval(130.0, 250.0, 140.0, 140.0, Lt1, Alpha(14)),
                    ],
                    [380.0, 120.0, 520.0, 190.0],
                    [380.0, 332.0, 520.0, 90.0],
                    Align::Left,
                    50.0,
                ),
                page(
                    true,
                    vec![rect(0.0, 0.0, 44.0, 540.0, A1, Plain), rect(44.0, 0.0, 6.0, 540.0, A2, Plain)],
                    [100.0, 110.0, 760.0, 200.0],
                    [100.0, 330.0, 760.0, 90.0],
                    Align::Left,
                    52.0,
                ),
            );
            l.title = [92.0, 30.0, 808.0, 100.0];
            l.body = [92.0, 146.0, 808.0, 341.0];
            l.title_size = 38.0;
            l
        }
        "Atlas" => {
            let stripe = |y: f64, h: f64| -> Vec<Deco> {
                [A1, A2, A3, A4, A5, A6].iter().enumerate().map(|(i, s)| rect(i as f64 * 160.0, y, 160.0, h, *s, Plain)).collect()
            };
            let mut l = look(
                stripe(0.0, 10.0),
                page(
                    false,
                    [A1, A2, A3, A4, A5, A6]
                        .iter()
                        .enumerate()
                        .map(|(i, s)| rect(i as f64 * 160.0, 0.0, 160.0, 150.0 + 60.0 * ((i % 3) as f64), *s, Plain))
                        .collect(),
                    [70.0, 250.0, 820.0, 120.0],
                    [70.0, 384.0, 820.0, 80.0],
                    Align::Left,
                    52.0,
                ),
                page(
                    false,
                    [A1, A2, A3, A4, A5, A6].iter().enumerate().map(|(i, s)| rect(i as f64 * 160.0, 0.0, 160.0, 36.0, *s, Plain)).collect(),
                    [70.0, 120.0, 820.0, 180.0],
                    [70.0, 320.0, 820.0, 90.0],
                    Align::Left,
                    48.0,
                ),
            );
            l.title = [60.0, 34.0, 840.0, 96.0];
            l.title_size = 38.0;
            l
        }
        "Aurora" => {
            let mut l = look(
                vec![
                    oval(620.0, -170.0, 420.0, 420.0, A1, Alpha(28)),
                    oval(760.0, -90.0, 320.0, 320.0, A2, Alpha(30)),
                    oval(690.0, 10.0, 220.0, 220.0, A3, Alpha(30)),
                ],
                page(
                    true,
                    vec![
                        oval(380.0, -130.0, 620.0, 620.0, A1, Alpha(45)),
                        oval(560.0, 90.0, 560.0, 560.0, A2, Alpha(40)),
                        oval(250.0, 230.0, 440.0, 440.0, A3, Alpha(35)),
                        oval(700.0, 250.0, 240.0, 240.0, A4, Alpha(45)),
                    ],
                    [70.0, 140.0, 560.0, 180.0],
                    [70.0, 340.0, 520.0, 90.0],
                    Align::Left,
                    54.0,
                ),
                page(
                    true,
                    vec![oval(540.0, -80.0, 620.0, 620.0, A1, Alpha(40)), oval(720.0, 220.0, 380.0, 380.0, A3, Alpha(40))],
                    [70.0, 120.0, 560.0, 180.0],
                    [70.0, 320.0, 520.0, 90.0],
                    Align::Left,
                    48.0,
                ),
            );
            l.title_slot = Dk2;
            l
        }
        "Bauhaus" => {
            let mut l = look(
                vec![
                    rect(0.0, 0.0, 960.0, 540.0, Bg2, Plain),
                    rect(0.0, 512.0, 960.0, 28.0, Tx1, Plain),
                    oval(850.0, 440.0, 56.0, 56.0, A1, Plain),
                    rect(912.0, 440.0, 24.0, 56.0, A3, Plain),
                    rect(60.0, 134.0, 120.0, 8.0, A1, Plain),
                ],
                page(
                    false,
                    vec![
                        rect(0.0, 0.0, 960.0, 540.0, Bg2, Plain),
                        oval(540.0, 70.0, 340.0, 340.0, A1, Plain),
                        rect(500.0, 300.0, 260.0, 220.0, A2, Plain),
                        shape("triangle", 700.0, 250.0, 220.0, 220.0, A3, Plain),
                        rect(0.0, 512.0, 960.0, 28.0, Tx1, Plain),
                    ],
                    [60.0, 140.0, 440.0, 220.0],
                    [60.0, 380.0, 420.0, 90.0],
                    Align::Left,
                    52.0,
                ),
                page(
                    false,
                    vec![
                        rect(0.0, 0.0, 960.0, 540.0, Bg2, Plain),
                        oval(640.0, 120.0, 220.0, 220.0, A3, Plain),
                        rect(0.0, 512.0, 960.0, 28.0, A2, Plain),
                    ],
                    [60.0, 140.0, 540.0, 200.0],
                    [60.0, 360.0, 520.0, 90.0],
                    Align::Left,
                    50.0,
                ),
            );
            l.title = [60.0, 40.0, 840.0, 92.0];
            l.body = [60.0, 156.0, 840.0, 340.0];
            l.caps = false;
            l.title_size = 38.0;
            l
        }
        "Blueprint" => {
            let mut grid: Vec<Deco> = vec![];
            for i in 0..=16 {
                grid.push(rect(i as f64 * 60.0, 0.0, 0.75, 540.0, A1, Alpha(18)));
            }
            for j in 0..=9 {
                grid.push(rect(0.0, j as f64 * 60.0, 960.0, 0.75, A1, Alpha(18)));
            }
            let mut content = grid.clone();
            content.push(rect(60.0, 136.0, 840.0, 1.5, A1, Plain));
            let mut cover = grid.clone();
            cover.push(oval(560.0, 90.0, 300.0, 300.0, A1, Plain).stroke(2.0));
            cover.push(oval(610.0, 140.0, 200.0, 200.0, A2, Plain).stroke(1.5));
            cover.push(rect(80.0, 330.0, 120.0, 3.0, A2, Plain));
            let mut sect = grid;
            sect.push(oval(620.0, 130.0, 240.0, 240.0, A1, Plain).stroke(2.0));
            sect.push(rect(80.0, 310.0, 100.0, 3.0, A2, Plain));
            let mut l = look(
                content,
                page(false, cover, [80.0, 130.0, 520.0, 190.0], [80.0, 350.0, 500.0, 80.0], Align::Left, 46.0),
                page(false, sect, [80.0, 110.0, 520.0, 190.0], [80.0, 330.0, 500.0, 80.0], Align::Left, 42.0),
            );
            l.title_size = 34.0;
            l
        }
        "Botanica" => {
            let mut l = look(
                vec![
                    shape("teardrop", -50.0, 400.0, 170.0, 170.0, A1, Alpha(80)).flip(true, false),
                    shape("teardrop", 40.0, 450.0, 110.0, 110.0, A2, Alpha(80)).flip(true, false),
                    shape("teardrop", 840.0, -50.0, 170.0, 170.0, A1, Alpha(70)).flip(false, true),
                    rect(60.0, 138.0, 840.0, 1.0, A1, Plain),
                ],
                page(
                    false,
                    vec![
                        shape("teardrop", 600.0, 60.0, 300.0, 300.0, A1, Alpha(85)).flip(false, true),
                        shape("teardrop", 740.0, 230.0, 220.0, 220.0, A2, Alpha(85)),
                        shape("teardrop", 520.0, 300.0, 200.0, 200.0, A4, Alpha(75)).flip(true, false),
                        rect(80.0, 330.0, 110.0, 2.0, A2, Plain),
                    ],
                    [80.0, 120.0, 470.0, 200.0],
                    [80.0, 350.0, 440.0, 80.0],
                    Align::Left,
                    50.0,
                ),
                page(
                    false,
                    vec![
                        shape("teardrop", 700.0, 40.0, 280.0, 280.0, A1, Alpha(80)).flip(false, true),
                        shape("teardrop", 600.0, 260.0, 200.0, 200.0, A2, Alpha(70)),
                    ],
                    [80.0, 110.0, 560.0, 190.0],
                    [80.0, 320.0, 500.0, 80.0],
                    Align::Left,
                    46.0,
                ),
            );
            l.title_bold = false;
            l.title_size = 38.0;
            l.title_slot = Dk2;
            l
        }
        "Dusk" => {
            let mut l = look(
                vec![
                    oval(640.0, 470.0, 460.0, 460.0, A1, Alpha(35)),
                    oval(720.0, 500.0, 300.0, 300.0, A2, Alpha(40)),
                    rect(60.0, 136.0, 70.0, 4.0, A1, Plain),
                ],
                page(
                    false,
                    vec![
                        oval(200.0, 300.0, 560.0, 560.0, A1, Alpha(45)),
                        oval(290.0, 360.0, 380.0, 380.0, A2, Alpha(55)),
                        oval(360.0, 430.0, 240.0, 240.0, A3, Alpha(60)),
                    ],
                    [110.0, 80.0, 740.0, 160.0],
                    [110.0, 252.0, 740.0, 70.0],
                    Align::Center,
                    54.0,
                ),
                page(
                    false,
                    vec![oval(520.0, 330.0, 640.0, 640.0, A1, Alpha(40)), oval(640.0, 420.0, 400.0, 400.0, A2, Alpha(45))],
                    [80.0, 90.0, 700.0, 190.0],
                    [80.0, 296.0, 600.0, 80.0],
                    Align::Left,
                    48.0,
                ),
            );
            l.title_size = 38.0;
            l
        }
        "Gazette" => {
            let mut l = look(
                vec![rect(60.0, 26.0, 840.0, 8.0, Tx1, Plain), rect(60.0, 38.0, 840.0, 1.5, Tx1, Plain), rect(60.0, 140.0, 840.0, 1.5, Tx1, Plain)],
                page(
                    false,
                    vec![
                        rect(60.0, 52.0, 840.0, 12.0, Tx1, Plain),
                        rect(60.0, 70.0, 840.0, 2.0, Tx1, Plain),
                        rect(60.0, 452.0, 840.0, 2.0, Tx1, Plain),
                        rect(60.0, 462.0, 120.0, 6.0, A1, Plain),
                    ],
                    [70.0, 110.0, 820.0, 200.0],
                    [70.0, 330.0, 820.0, 90.0],
                    Align::Left,
                    60.0,
                ),
                page(
                    false,
                    vec![
                        rect(60.0, 120.0, 840.0, 8.0, Tx1, Plain),
                        rect(60.0, 134.0, 840.0, 1.5, Tx1, Plain),
                        rect(60.0, 436.0, 120.0, 6.0, A1, Plain),
                    ],
                    [70.0, 130.0, 820.0, 220.0],
                    [70.0, 366.0, 820.0, 56.0],
                    Align::Left,
                    58.0,
                ),
            );
            l.title = [60.0, 42.0, 840.0, 96.0];
            l.title_size = 38.0;
            l
        }
        "Facet" => {
            let cluster = |x: f64, y: f64, s: f64, fh: bool, fv: bool| -> Vec<Deco> {
                vec![
                    shape("rtTriangle", x, y, s, s, A1, Plain).flip(fh, fv),
                    shape("rtTriangle", x + s * 0.5, y + s * 0.5, s * 0.6, s * 0.6, A2, Plain).flip(!fh, !fv),
                    shape("rtTriangle", x, y + s * 0.6, s * 0.5, s * 0.5, A3, Alpha(85)).flip(fh, !fv),
                ]
            };
            let mut cover = vec![];
            for (x, y, s) in [(0.0, 0.0, 380.0), (60.0, 330.0, 180.0)] {
                cover.extend(cluster(x, y, s, false, false));
            }
            let mut l = look(
                {
                    let mut v = cluster(760.0, 360.0, 210.0, true, true);
                    v.push(rect(60.0, 138.0, 60.0, 5.0, A1, Plain));
                    v
                },
                page(true, cover, [420.0, 130.0, 480.0, 190.0], [420.0, 340.0, 480.0, 90.0], Align::Left, 48.0),
                page(true, cluster(0.0, 120.0, 300.0, false, false), [360.0, 140.0, 540.0, 190.0], [360.0, 350.0, 540.0, 90.0], Align::Left, 46.0),
            );
            l.title_size = 38.0;
            l
        }
        "Mosaic" => {
            let tiles = |x0: f64, y0: f64, s: f64, cols: usize, rows: usize| -> Vec<Deco> {
                let cs = [A1, A2, A3, A4, A5, A6];
                let mut v = vec![];
                for r in 0..rows {
                    for c in 0..cols {
                        let slot = cs[(r * 3 + c * 2) % 6];
                        let tone = if (r + c) % 3 == 0 {
                            Plain
                        } else if (r + c) % 3 == 1 {
                            Tint(25)
                        } else {
                            Alpha(70)
                        };
                        v.push(rect(x0 + c as f64 * (s + 4.0), y0 + r as f64 * (s + 4.0), s, s, slot, tone));
                    }
                }
                v
            };
            let mut l = look(
                tiles(60.0, 506.0, 22.0, 12, 1),
                page(true, tiles(560.0, 60.0, 96.0, 4, 4), [60.0, 140.0, 470.0, 190.0], [60.0, 350.0, 440.0, 90.0], Align::Left, 50.0),
                page(true, tiles(660.0, 150.0, 70.0, 4, 3), [60.0, 120.0, 560.0, 190.0], [60.0, 330.0, 520.0, 90.0], Align::Left, 46.0),
            );
            l.title_size = 38.0;
            l.title_slot = Dk2;
            l
        }
        "Orbit" => {
            let mut l = look(
                vec![
                    oval(700.0, -170.0, 420.0, 420.0, A1, Alpha(60)).stroke(1.5),
                    oval(770.0, -100.0, 280.0, 280.0, A2, Alpha(60)).stroke(1.5),
                    oval(838.0, -34.0, 28.0, 28.0, A3, Plain),
                ],
                page(
                    false,
                    vec![
                        oval(440.0, -80.0, 700.0, 700.0, A1, Alpha(40)).stroke(1.5),
                        oval(520.0, 0.0, 540.0, 540.0, A2, Alpha(50)).stroke(1.5),
                        oval(600.0, 80.0, 380.0, 380.0, A5, Alpha(60)).stroke(1.5),
                        oval(745.0, 225.0, 90.0, 90.0, A1, Plain),
                        oval(572.0, 64.0, 34.0, 34.0, A3, Plain),
                        oval(950.0, 300.0, 22.0, 22.0, A2, Plain),
                    ],
                    [80.0, 140.0, 500.0, 180.0],
                    [80.0, 340.0, 460.0, 90.0],
                    Align::Left,
                    52.0,
                ),
                page(
                    false,
                    vec![
                        oval(560.0, 20.0, 560.0, 560.0, A1, Alpha(40)).stroke(1.5),
                        oval(660.0, 120.0, 360.0, 360.0, A2, Alpha(50)).stroke(1.5),
                        oval(770.0, 230.0, 80.0, 80.0, A1, Plain),
                    ],
                    [80.0, 110.0, 520.0, 190.0],
                    [80.0, 320.0, 460.0, 90.0],
                    Align::Left,
                    48.0,
                ),
            );
            l.title_size = 38.0;
            l
        }
        "Origami" => {
            let mut l = look(
                vec![
                    shape("rtTriangle", 740.0, 0.0, 220.0, 150.0, A1, Plain).flip(true, true),
                    shape("rtTriangle", 740.0, 0.0, 220.0, 150.0, A2, Plain).flip(true, false),
                    shape("rtTriangle", 0.0, 440.0, 140.0, 100.0, A3, Alpha(80)),
                ],
                page(
                    true,
                    vec![
                        shape("rtTriangle", 400.0, 0.0, 560.0, 540.0, A1, Plain).flip(true, true),
                        shape("rtTriangle", 400.0, 0.0, 560.0, 540.0, A2, Plain).flip(true, false),
                        shape("rtTriangle", 640.0, 180.0, 320.0, 360.0, A3, Plain).flip(true, false),
                        rect(70.0, 340.0, 90.0, 6.0, A2, Plain),
                    ],
                    [70.0, 120.0, 400.0, 210.0],
                    [70.0, 362.0, 380.0, 90.0],
                    Align::Left,
                    48.0,
                ),
                page(
                    true,
                    vec![
                        shape("rtTriangle", 560.0, 0.0, 400.0, 540.0, A1, Plain).flip(true, true),
                        shape("rtTriangle", 560.0, 0.0, 400.0, 540.0, A2, Plain).flip(true, false),
                    ],
                    [70.0, 110.0, 440.0, 200.0],
                    [70.0, 332.0, 400.0, 90.0],
                    Align::Left,
                    46.0,
                ),
            );
            l.title = [60.0, 34.0, 660.0, 100.0];
            l.title_size = 38.0;
            l
        }
        "Pulse" => {
            let pills = |x: f64, y: f64| -> Vec<Deco> {
                vec![
                    shape("roundRect", x, y, 300.0, 44.0, A1, Plain),
                    shape("roundRect", x + 60.0, y + 56.0, 240.0, 44.0, A2, Plain),
                    shape("roundRect", x + 20.0, y + 112.0, 280.0, 44.0, A3, Plain),
                    shape("roundRect", x + 110.0, y + 168.0, 190.0, 44.0, A4, Plain),
                ]
            };
            let mut l = look(
                vec![
                    rect(0.0, 0.0, 22.0, 540.0, A1, Plain),
                    rect(22.0, 0.0, 10.0, 540.0, A2, Plain),
                    shape("roundRect", 820.0, 508.0, 80.0, 14.0, A3, Plain),
                ],
                page(true, pills(600.0, 150.0), [70.0, 130.0, 500.0, 190.0], [70.0, 340.0, 470.0, 90.0], Align::Left, 56.0),
                page(true, pills(640.0, 190.0), [70.0, 110.0, 520.0, 190.0], [70.0, 320.0, 470.0, 90.0], Align::Left, 50.0),
            );
            l.title = [70.0, 34.0, 830.0, 98.0];
            l.body = [70.0, 148.0, 830.0, 339.0];
            l.title_size = 38.0;
            l
        }
        "Sandstone" => {
            let dunes = |y: f64| -> Vec<Deco> {
                vec![
                    shape("wave", -40.0, y, 1040.0, 90.0, A2, Alpha(55)),
                    shape("wave", -40.0, y + 34.0, 1040.0, 90.0, A1, Alpha(60)),
                    shape("wave", -40.0, y + 68.0, 1040.0, 90.0, A3, Alpha(70)),
                ]
            };
            let mut l = look(
                {
                    let mut v = vec![rect(0.0, 0.0, 960.0, 540.0, Bg2, Tint(0))];
                    v.extend(dunes(476.0));
                    v
                },
                page(
                    false,
                    {
                        let mut v = vec![rect(0.0, 0.0, 960.0, 540.0, Bg2, Plain)];
                        v.extend(dunes(360.0));
                        v.push(oval(740.0, 70.0, 110.0, 110.0, A2, Plain));
                        v
                    },
                    [90.0, 100.0, 780.0, 160.0],
                    [90.0, 272.0, 780.0, 70.0],
                    Align::Left,
                    52.0,
                ),
                page(
                    false,
                    {
                        let mut v = vec![rect(0.0, 0.0, 960.0, 540.0, Bg2, Plain)];
                        v.extend(dunes(380.0));
                        v
                    },
                    [90.0, 90.0, 780.0, 170.0],
                    [90.0, 276.0, 780.0, 70.0],
                    Align::Left,
                    48.0,
                ),
            );
            l.body = [60.0, 144.0, 840.0, 330.0];
            l.title_bold = false;
            l.title_size = 38.0;
            l.title_slot = Dk2;
            l
        }
        "Sunrise" => {
            let mut l = look(
                vec![
                    shape("pie", 750.0, 380.0, 360.0, 360.0, A2, Alpha(80)),
                    shape("pie", 810.0, 440.0, 240.0, 240.0, A1, Alpha(85)),
                    rect(60.0, 138.0, 70.0, 5.0, A1, Plain),
                ],
                page(
                    false,
                    vec![
                        rect(0.0, 0.0, 960.0, 540.0, Bg2, Plain),
                        oval(260.0, 280.0, 440.0, 440.0, A2, Plain),
                        oval(330.0, 350.0, 300.0, 300.0, A1, Plain),
                        oval(395.0, 415.0, 170.0, 170.0, A3, Plain),
                        rect(0.0, 462.0, 960.0, 78.0, Bg1, Plain),
                    ],
                    [110.0, 70.0, 740.0, 140.0],
                    [110.0, 218.0, 740.0, 60.0],
                    Align::Center,
                    52.0,
                ),
                page(
                    false,
                    vec![
                        rect(0.0, 0.0, 960.0, 540.0, Bg2, Plain),
                        oval(520.0, 300.0, 520.0, 520.0, A2, Plain),
                        oval(620.0, 400.0, 320.0, 320.0, A1, Plain),
                        rect(0.0, 478.0, 960.0, 62.0, Bg1, Plain),
                    ],
                    [80.0, 100.0, 600.0, 170.0],
                    [80.0, 286.0, 560.0, 70.0],
                    Align::Left,
                    48.0,
                ),
            );
            l.title_size = 38.0;
            l
        }
        "Terrazzo" => {
            let chips = |seed: usize, region: [f64; 4], n: usize| -> Vec<Deco> {
                let cs = [A1, A2, A3, A4, A5, A6];
                let presets = ["ellipse", "triangle", "rect", "hexagon", "diamond", "ellipse"];
                let mut v = vec![];
                let mut s = seed as u64 * 2_654_435_761 + 12345;
                let mut next = || {
                    s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                    ((s >> 33) as f64) / 2_147_483_648.0
                };
                for i in 0..n {
                    let (x, y, w) = (region[0] + next() * region[2], region[1] + next() * region[3], 14.0 + next() * 34.0);
                    let h = w * (0.6 + next() * 0.5);
                    v.push(shape(presets[i % presets.len()], x, y, w, h, cs[i % 6], Plain));
                }
                v
            };
            let mut l = look(
                {
                    let mut v = vec![rect(0.0, 0.0, 960.0, 540.0, Bg2, Plain)];
                    v.extend(chips(3, [20.0, 500.0, 920.0, 16.0], 18));
                    v.extend(chips(9, [840.0, 20.0, 90.0, 90.0], 6));
                    v
                },
                page(
                    false,
                    {
                        let mut v = vec![rect(0.0, 0.0, 960.0, 540.0, Bg2, Plain)];
                        v.extend(chips(5, [30.0, 30.0, 900.0, 470.0], 60));
                        v.push(rect(150.0, 150.0, 660.0, 240.0, Bg1, Plain));
                        v
                    },
                    [170.0, 160.0, 620.0, 130.0],
                    [170.0, 296.0, 620.0, 80.0],
                    Align::Center,
                    48.0,
                ),
                page(
                    false,
                    {
                        let mut v = vec![rect(0.0, 0.0, 960.0, 540.0, Bg2, Plain)];
                        v.extend(chips(11, [30.0, 30.0, 900.0, 470.0], 40));
                        v.push(rect(150.0, 170.0, 660.0, 200.0, Bg1, Plain));
                        v
                    },
                    [170.0, 176.0, 620.0, 110.0],
                    [170.0, 292.0, 620.0, 70.0],
                    Align::Center,
                    44.0,
                ),
            );
            l.title_size = 38.0;
            l
        }
        "Zenith" => {
            let mut l = look(
                vec![rect(425.0, 24.0, 110.0, 6.0, A1, Plain)],
                page(
                    false,
                    vec![
                        rect(60.0, 60.0, 840.0, 1.0, Tx1, Tint(50)),
                        rect(60.0, 480.0, 840.0, 1.0, Tx1, Tint(50)),
                        rect(425.0, 236.0, 110.0, 6.0, A1, Plain),
                    ],
                    [110.0, 100.0, 740.0, 130.0],
                    [110.0, 266.0, 740.0, 100.0],
                    Align::Center,
                    56.0,
                ),
                page(
                    true,
                    vec![rect(425.0, 150.0, 110.0, 6.0, A1, Plain)],
                    [110.0, 170.0, 740.0, 130.0],
                    [110.0, 316.0, 740.0, 80.0],
                    Align::Center,
                    52.0,
                ),
            );
            l.title = [110.0, 40.0, 740.0, 92.0];
            l.body = [110.0, 148.0, 740.0, 340.0];
            l.title_align = Align::Center;
            l.title_size = 36.0;
            l
        }
        _ => return None,
    };
    Some(l)
}

fn scaled(r: [f64; 4], sx: f64, sy: f64) -> Xfrm {
    Xfrm::new(r[0] * sx, r[1] * sy, r[2] * sx, r[3] * sy)
}

fn deco_shape(id: u32, n: usize, d: &Deco, sx: f64, sy: f64) -> Shape {
    let color = d.color();
    let none = Line { fill: Some(Fill::None), ..Default::default() };
    let (fill, line) = match d.outline {
        None => (Fill::solid(color), none),
        Some(w) => (Fill::None, Line { fill: Some(Fill::solid(color)), width: Some(w), ..Default::default() }),
    };
    let mut x = scaled(d.rect, sx, sy);
    x.flip_h = d.flip_h;
    x.flip_v = d.flip_v;
    Shape {
        id: ShapeId(id),
        name: format!("Design {n}"),
        xfrm: Some(x),
        geom: Geom::Preset { name: d.preset.into(), adj: vec![] },
        fill: Some(fill),
        line: Some(line),
        decorative: true,
        ..Default::default()
    }
}

fn background(bg: &Option<(S, Tone)>) -> Option<Background> {
    match bg {
        Some((slot, tone)) => Some(Background::Fill { fill: Fill::solid(Deco::new("rect", [0.0; 4], *slot, *tone).color()) }),
        None => Some(Background::Ref { idx: 1001, color: ColorRef::scheme(Bg1) }),
    }
}

fn set_box(s: &mut Shape, r: [f64; 4], sx: f64, sy: f64) {
    s.xfrm = Some(scaled(r, sx, sy));
}

fn level(align: Align, size: f64, bold: Option<bool>, slot: Option<S>, caps: bool) -> LevelStyle {
    LevelStyle {
        para: ParaProps { align: Some(align), ..Default::default() },
        run: RunProps {
            size: Some(size),
            bold,
            fill: slot.map(|s| Fill::solid(ColorRef::scheme(s))),
            caps: caps.then_some(Caps::All),
            ..Default::default()
        },
    }
}

/// Re-style a page layout (title slide or section header) for `page`.
fn apply_page(l: &mut Layout, p: &Page, next: &mut u32, sx: f64, sy: f64, look: &Look) {
    l.background = background(&p.bg);
    l.show_master_shapes = false;
    l.color_map = p.inverse.then(|| {
        [("bg1", "dk2"), ("tx1", "lt1"), ("bg2", "dk1"), ("tx2", "lt2")].iter().map(|(a, b)| ((*a).to_string(), (*b).to_string())).collect()
    });
    for s in &mut l.shapes {
        match s.ph.as_ref().map(|p| p.kind) {
            Some(PhType::CtrTitle | PhType::Title) => {
                set_box(s, p.title, sx, sy);
                if let Some(t) = s.text.as_mut() {
                    t.body.anchor = Some(p.anchor);
                    t.list_style.set(0, level(p.align, p.size, Some(look.title_bold), Some(Tx1), look.caps));
                }
            }
            Some(PhType::SubTitle | PhType::Body) => {
                set_box(s, p.sub, sx, sy);
                if let Some(t) = s.text.as_mut() {
                    let mut ls = t.list_style.level(0).cloned().unwrap_or_default();
                    ls.para.align = Some(p.align);
                    t.list_style.set(0, ls);
                }
            }
            _ => {}
        }
    }
    let mut art: Vec<Shape> = vec![];
    for (i, d) in p.deco.iter().enumerate() {
        *next += 1;
        art.push(deco_shape(*next, i + 1, d, sx, sy));
    }
    art.append(&mut l.shapes);
    l.shapes = art;
}

/// Dress `master` (as `defaults::build_master` made it, for `size`) in `look`. `next` is the last
/// object id in use; it is advanced for every shape added.
pub fn decorate(master: &mut Master, look: &Look, size: Size, next: &mut u32) {
    let (sx, sy) = (size.width / 960.0, size.height / 540.0);
    master.background = background(&look.bg);
    let mut art: Vec<Shape> = vec![];
    for (i, d) in look.deco.iter().enumerate() {
        *next += 1;
        art.push(deco_shape(*next, i + 1, d, sx, sy));
    }
    art.append(&mut master.shapes);
    master.shapes = art;
    let level_run = |bold: bool| level(look.title_align, look.title_size, Some(bold), Some(look.title_slot), look.caps);
    if let Some(mut l0) = master.title_style.level(0).cloned() {
        l0.para.align = Some(look.title_align);
        l0.run.size = Some(look.title_size);
        l0.run.bold = Some(look.title_bold);
        l0.run.fill = level_run(look.title_bold).run.fill;
        l0.run.caps = look.caps.then_some(Caps::All);
        master.title_style.set(0, l0);
    }
    let [bx, by, bw, bh] = look.body;
    let [tx, ty, tw, th] = look.title;
    for s in &mut master.shapes {
        match s.ph.as_ref().map(|p| p.kind) {
            Some(PhType::Title) => {
                set_box(s, look.title, sx, sy);
                if let Some(t) = s.text.as_mut() {
                    t.body.anchor = Some(look.title_anchor);
                }
            }
            Some(PhType::Body) => set_box(s, look.body, sx, sy),
            _ => {}
        }
    }
    let content_title_style = |align: Align| level(align, look.title_size, Some(look.title_bold), Some(look.title_slot), look.caps);
    for l in &mut master.layouts {
        match l.kind {
            LayoutType::Title => apply_page(l, &look.cover, next, sx, sy, look),
            LayoutType::SectionHeader => apply_page(l, &look.section, next, sx, sy, look),
            LayoutType::Blank => {}
            LayoutType::VerticalTitleAndText => {
                l.show_master_shapes = false;
                l.background = background(&look.bg);
                let mut art: Vec<Shape> = vec![];
                for (i, d) in look.deco.iter().enumerate().filter(|(_, d)| d.rect[2] > 100.0 && d.rect[3] > 100.0 && d.slot != look.title_slot) {
                    *next += 1;
                    art.push(deco_shape(*next, i + 1, d, sx, sy));
                }
                art.append(&mut l.shapes);
                l.shapes = art;
                for s in &mut l.shapes {
                    if s.ph.as_ref().is_some_and(|p| p.kind == PhType::Title)
                        && let Some(t) = s.text.as_mut()
                    {
                        t.list_style.set(0, level(Align::Left, look.title_size, Some(look.title_bold), Some(Tx1), look.caps));
                    }
                }
            }
            LayoutType::ContentWithCaption | LayoutType::PictureWithCaption => {
                let (cap_w, gap) = (bw * 0.38, 24.0);
                for s in &mut l.shapes {
                    match (s.ph.as_ref().map(|p| p.kind), s.ph.as_ref().map(|p| p.idx)) {
                        (Some(PhType::Title), _) => {
                            set_box(s, [tx, ty, cap_w.max(tw * 0.4), th], sx, sy);
                            if let Some(t) = s.text.as_mut() {
                                t.body.anchor = Some(Anchor::Middle);
                                t.list_style.set(0, content_title_style(Align::Left));
                                if let Some(r) = t.list_style.level(0).cloned().map(|mut l| {
                                    l.run.size = Some((look.title_size * 0.8).max(24.0));
                                    l
                                }) {
                                    t.list_style.set(0, r);
                                }
                            }
                        }
                        (Some(PhType::Body), Some(2)) => set_box(s, [bx, by, cap_w, bh], sx, sy),
                        (Some(PhType::Obj | PhType::Picture), _) => set_box(s, [bx + cap_w + gap, by, bw - cap_w - gap, bh], sx, sy),
                        _ => {}
                    }
                }
            }
            _ => {
                let cols = if matches!(l.kind, LayoutType::TwoContent | LayoutType::Comparison) { 2.0 } else { 1.0 };
                let col_w = (bw - 16.0) / cols;
                for s in &mut l.shapes {
                    let idx = s.ph.as_ref().map_or(0, |p| p.idx);
                    match s.ph.as_ref().map(|p| p.kind) {
                        Some(PhType::Title) => {
                            set_box(s, look.title, sx, sy);
                            if let Some(t) = s.text.as_mut() {
                                t.body.anchor = Some(look.title_anchor);
                            }
                        }
                        Some(PhType::Obj | PhType::Body) if l.kind == LayoutType::Comparison => {
                            let col = if idx <= 2 { 0.0 } else { 1.0 };
                            let head = idx == 1 || idx == 3;
                            let (y, h) = if head { (by - 10.0, 56.0) } else { (by + 52.0, bh - 52.0) };
                            set_box(s, [bx + col * (col_w + 16.0), y, col_w, h], sx, sy);
                        }
                        Some(PhType::Obj | PhType::Body) if cols > 1.0 => {
                            let col = if idx <= 1 { 0.0 } else { 1.0 };
                            set_box(s, [bx + col * (col_w + 16.0), by, col_w, bh], sx, sy);
                        }
                        Some(PhType::Obj | PhType::Body) => set_box(s, look.body, sx, sy),
                        _ => {}
                    }
                }
            }
        }
    }
}

/// One decoration in a gallery tile, with positions as fractions of the slide and its colour
/// resolved (alpha included).
#[derive(Clone, Debug, PartialEq)]
pub struct PreviewShape {
    pub preset: &'static str,
    pub rect: [f64; 4],
    pub color: lamina_color::Rgba,
    pub outline: bool,
    pub flip_h: bool,
    pub flip_v: bool,
}

/// A design's title slide in miniature for the Design ▸ Themes gallery.
#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    pub background: lamina_color::Rgba,
    pub text: lamina_color::Rgba,
    pub shapes: Vec<PreviewShape>,
    /// Where the title sits (fractions of the slide) and how it is aligned.
    pub title: [f64; 4],
    pub align: Align,
}

/// The title slide of `theme` in miniature, or `None` for a theme with no design of its own (the
/// gallery then draws its palette).
pub fn preview(theme: &crate::Theme) -> Option<Preview> {
    let look = look_for(&theme.name)?;
    let page = &look.cover;
    let mut scheme = theme.colors.clone();
    if page.inverse {
        // Light and dark swapped, as the layout's colour map does.
        let (dk1, lt1, dk2) = (scheme.get(S::Dk1), scheme.get(S::Lt1), scheme.get(S::Dk2));
        if let Some(c) = scheme.colors.get_mut(0) {
            *c = lt1;
        }
        if let Some(c) = scheme.colors.get_mut(1) {
            *c = dk2;
        }
        if let Some(c) = scheme.colors.get_mut(3) {
            *c = dk1;
        }
    }
    let resolve = |slot: S, tone: Tone| Deco::new("rect", [0.0; 4], slot, tone).color().resolve(&scheme, None);
    let background = page.bg.map_or_else(|| scheme.get(Bg1), |(s, t)| resolve(s, t));
    let shapes = page
        .deco
        .iter()
        .map(|d| PreviewShape {
            preset: d.preset,
            rect: [d.rect[0] / 960.0, d.rect[1] / 540.0, d.rect[2] / 960.0, d.rect[3] / 540.0],
            color: resolve(d.slot, d.tone),
            outline: d.outline.is_some(),
            flip_h: d.flip_h,
            flip_v: d.flip_v,
        })
        .collect();
    let t = page.title;
    Some(Preview { background, text: scheme.get(Tx1), shapes, title: [t[0] / 960.0, t[1] / 540.0, t[2] / 960.0, t[3] / 540.0], align: page.align })
}
