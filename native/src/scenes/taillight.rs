//! Tail light: a car's rear light at night, after the owner's pictures of the
//! new Audi RS 5 (the first lamp; later cars will be variants of this
//! wallpaper, each a `Lamp`). One bright line runs the whole width; above it at
//! each end, across a thin dark gap, stand three leaning panels, each a
//! chequerboard of lit segments and dark red glass, the innermost the thinnest
//! and each one out taller, so their tops rise towards the lamp's ends. Below,
//! a wet road gives the light back in broken streaks of characters.
//!
//! The lamp is solid and clean: every cell in it is a full block (the cells are
//! small, 360 rows to a screen, so a segment is a clean leaning rhombus), each
//! segment one flat colour. Nothing moves but the light: a soft swell travels
//! out from the middle along the line every few seconds, a slow ripple of white
//! heat runs outwards through the lit segments, and now and then a panel's
//! chequerboard changes over to its other set of segments and back.
//!
//! Reactions: a message sweeps out from the middle in the app's colour (the way
//! a turn signal runs) and fades over its afterglow; every waiting app holds a
//! panel in its colour, breathing (rest the cursor on it to mark it seen); a
//! flash brightens everything.
//!
//! Laid out on the CPU each frame into a `Grid`, drawn by either renderer, so
//! the two look the same. The web mock is docs/ideas/web/src/wallpapers/signature.js
//! (on the owner's machine only). Options: ?road=0 (no reflection).

use super::night::{Flags, Grid};
use super::techy;
use super::{Device, Look, Opts, Out, Painter, Target};
use crate::cpu::Frame;
use crate::gpu::{FontSize, Gpu};
use crate::noise::{hash, sstep};
use std::f64::consts::TAU;

/// 360 rows to a 16:9 screen: small enough for a segment to be the size it is on the car and still a clean rhombus
const FINE: FontSize = FontSize { rows: 360.0, min: 1.0, max: 12.0, line: 1.02 };

/// How many times narrower than 16:9 the screen is (1 for 16:9 and wider). The
/// lamp spans the width, so on a narrower screen the cells are that much
/// smaller and the lamp's own measures in rows that much fewer: the panels
/// keep their shape on a tall screen instead of turning into tall slivers.
fn narrow(to: Target) -> f32 {
    (16.0 / 9.0 / (to.px_w as f32 / to.px_h as f32)).max(1.0)
}
/// A full cell: the atlas draws it as one (gpu.rs), so the lamp is one solid surface
const BLOCK: char = '█';
const GLYPHS: &str = "█.:'|-";
/// Seconds between swells along the line, and that a message takes from the middle to the ends
const PERIOD: f64 = 9.0;
const SWEEP: f64 = 1.8;

/// What one car's lamp is made of
struct Lamp {
    /// a panel's segments across and up (counted on the car)
    across: i32,
    up: i32,
    /// a segment's height in rows, inner panel to outer: each panel taller than the one inside it
    seg_rows: [i32; 3],
    /// an unlit segment: dark glass, a share of the light
    glass: f64,
    /// the light's colour, and what it runs towards when brighter than its own
    ink: [f64; 3],
    hot: [f64; 3],
}

/// The Audi RS 5 (2026): seven segments across and four up, the top row lit at both corners
const RS5: Lamp = Lamp {
    across: 7,
    up: 4,
    seg_rows: [2, 3, 4],
    glass: 0.13,
    ink: [1.0, 0.149, 0.180],
    hot: [1.0, 0.804, 0.765],
};

/// One leaning panel, in columns counted out from the middle of the lamp
struct Panel {
    /// its bottom row's first column, how many columns and rows it is
    start: i32,
    wide: i32,
    tall: i32,
    /// a segment's height in rows
    hs: i32,
    /// columns each row up leans out (fractions too)
    shear: f64,
}

impl Panel {
    /// How many columns further out row i (from the bottom) starts: the same
    /// lean every row, so every edge is the same clean staircase
    fn lean(&self, i: f64) -> i32 {
        (i * self.shear).round() as i32
    }
}

struct TailLight {
    grid: Grid,
    lamp: &'static Lamp,
    road: bool,
    /// the two middle columns (the same when the count is odd), and from the middle to the lamp's end
    mid_l: i32,
    mid_r: i32,
    reach: i32,
    /// rows: the line's top and thickness, the dark gap over it, where the road starts and how far down it shows
    row0: i32,
    line: i32,
    gap: i32,
    ground: i32,
    depth: i32,
    /// a segment's width in columns
    seg: i32,
    /// rows and columns of these cells to one of the coarser cells the measures were tuned in
    rq: f64,
    cq: f64,
    /// a side's panels, inner to outer
    panels: Vec<Panel>,
    /// per column out from the middle: how many rows of panel stand over it
    over: Vec<f64>,
    /// per column this frame: brightness and colour
    k: Vec<f64>,
    colour: Vec<[f64; 3]>,
}

pub fn taillight(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    taillight_on(Some(gpu), to, opts)
}
/// The same drawn on the CPU
pub fn taillight_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(taillight_on(None, to, opts))
}

fn taillight_on(gpu: Device, to: Target, opts: &Opts) -> Box<dyn Painter> {
    // the blocks fill their rows, so the lamp is one solid surface
    let n = narrow(to);
    let grid = Grid::new(gpu, to, "taillight", FontSize { rows: FINE.rows * n, ..FINE }, GLYPHS, Flags { fill: true, ..Default::default() });
    let lamp = &RS5;
    let d = grid.dims();
    let (cols, rows) = (grid.cols as i32, grid.rows as i32);
    let aspect = d.w / d.h;
    let reach = (cols as f32 * if aspect < 1.0 { 0.45 } else { 0.42 }).round() as i32;
    let rowsf = rows as f64;
    // the lamp's measures in rows: what they are on a 16:9 screen this size
    let lamp_rows = rowsf / n as f64;
    // measured on a picture from straight behind: line and gap each about a ninetieth of the screen's height
    let line = ((lamp_rows * 0.011).round() as i32).max(1);
    // on the car a panel is about 0.135 of the lamp's half-width
    let seg = ((0.135 * reach as f64 / lamp.across as f64).round() as i32).max(2);
    let row0 = (rowsf * 0.46).round() as i32;
    // the panels, laid out from near the lamp's end inwards (the outer one stops a twentieth short of the end)
    let wide = lamp.across * seg;
    let gap = ((0.055 * reach as f64).round() as i32).max(2);
    let mut panels = Vec::new();
    let mut last = (0.95 * reach as f64).round() as i32; // the next panel's last column, at its top
    for p in (0..3).rev() {
        // whole steps, so each panel is always taller than the one inside it
        let hs = lamp.seg_rows[p] * ((lamp_rows / 360.0).round() as i32).max(1);
        let tall = lamp.up * hs;
        let mut panel = Panel { start: 0, wide, tall, hs, shear: (0.55 * d.ch / d.cw) as f64 }; // about 30 degrees
        panel.start = last - panel.lean((tall - 1) as f64) - wide + 1;
        last = panel.start - gap - 1; // the next one in ends a gap before this one starts
        panels.push(panel);
    }
    panels.reverse();
    let mut over = vec![0.0; reach as usize + 2];
    for p in &panels {
        for i in 0..p.tall {
            for q in 0..p.wide {
                let off = p.start + q + p.lean(i as f64);
                if (0..=reach).contains(&off) {
                    over[off as usize] += 1.0;
                }
            }
        }
    }
    Box::new(TailLight {
        lamp,
        road: opts.get("road").is_none_or(|v| v != "0"),
        mid_l: (cols - 1) / 2,
        mid_r: cols / 2,
        reach,
        row0,
        line,
        gap: line,
        ground: row0 + line + (lamp_rows * 0.017).round() as i32,
        depth: (lamp_rows * 0.24).round() as i32,
        seg,
        rq: lamp_rows / 105.0,
        cq: cols as f64 / 320.0,
        panels,
        over,
        k: vec![0.0; cols as usize],
        colour: vec![[0.0; 3]; cols as usize],
        grid,
    })
}

impl Painter for TailLight {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        self.frame(&mut Out::Gpu(gpu, target), look)
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        self.frame(&mut Out::Cpu(frame), look)
    }
}

/// The side a waiting app's panel is on (left and right in turn), and which panel (from the outside in)
fn side_of(i: usize) -> i32 {
    if i % 2 == 1 { 1 } else { -1 }
}
fn panel_of(i: usize) -> usize {
    2 - (i / 2) % 3
}

fn mix(a: [f64; 3], b: [f32; 3], w: f64) -> [f64; 3] {
    [0, 1, 2].map(|j| a[j] + (b[j] as f64 - a[j]) * w)
}

impl TailLight {
    /// Columns from the middle (0 on the two middle ones), and the column that far out on a side
    fn away(&self, c: i32) -> i32 {
        if c <= self.mid_l { self.mid_l - c } else { c - self.mid_r }
    }
    fn column(&self, side: i32, off: i32) -> i32 {
        if side < 0 { self.mid_l - off } else { self.mid_r + off }
    }

    /// A colour at brightness k: itself up to 1, running to white-hot above
    fn tone(&self, c: [f64; 3], k: f64) -> [f64; 3] {
        let v = k.min(1.0);
        let w = ((k - 0.95) * 1.5).clamp(0.0, 0.85);
        [0, 1, 2].map(|j| c[j] * v + (self.lamp.hot[j] - c[j] * v) * w)
    }

    /// Where a waiting app's panel is, in screen heights
    fn place(&self, i: usize) -> (f64, f64) {
        let d = self.grid.dims();
        let p = &self.panels[panel_of(i)];
        let off = p.start as f64 + p.wide as f64 / 2.0 + p.lean((p.tall - 1) as f64) as f64 / 2.0;
        let c = if side_of(i) < 0 { self.mid_l as f64 - off } else { self.mid_r as f64 + off };
        ((c + 0.5) * (d.cw / d.h) as f64, (self.row0 - self.gap) as f64 * (d.ch / d.h) as f64 - p.tall as f64 / 2.0 * (d.ch / d.h) as f64)
    }

    /// The light along the lamp, column by column: the swell, messages sweeping out, the flash
    fn light(&mut self, look: &Look) {
        let (apps, now, t) = (look.apps, look.now, look.t);
        let flash = apps.flash(now) as f64;
        // the swell: from before the middle to past the ends
        let at = -0.22 + 1.55 * ((t / PERIOD) % 1.0);
        for c in 0..self.k.len() {
            let u = self.away(c as i32) as f64 / self.reach as f64;
            if u > 1.02 {
                self.k[c] = 0.0;
                continue;
            }
            let s = (u - at) / 0.17;
            let mut k = 1.0 + 0.45 * (-s * s).exp();
            let mut colour = self.lamp.ink;
            for m in &apps.messages {
                let age = now - m.t0;
                let front = age / SWEEP;
                let here = (age - u * SWEEP).max(0.0); // seconds since the sweep reached this column
                let a = ((front - u) / 0.1).clamp(0.0, 1.0) * (-(here / m.tau).powf(1.5)).exp();
                let e = (front - u) / 0.06;
                let edge = if front < 1.4 { (-e * e).exp() } else { 0.0 };
                colour = mix(colour, m.colour, (0.92 * a + 0.5 * edge).min(1.0));
                k += 0.2 * a + 0.5 * edge;
            }
            self.k[c] = k * (1.0 + 0.6 * flash);
            self.colour[c] = colour;
        }
    }

    /// Work out this frame and draw it to `out`. Returns the waiting app under the cursor.
    fn frame(&mut self, out: &mut Out, look: &Look) -> Option<String> {
        let (apps, now, t) = (look.apps, look.now, look.t);
        let (cols, rows) = (self.grid.cols as i32, self.grid.rows as i32);
        self.light(look);
        self.grid.clear();

        // ---- the line, the whole width ----
        for c in (self.mid_l - self.reach).max(0)..=(self.mid_r + self.reach).min(cols - 1) {
            let col = self.tone(self.colour[c as usize], self.k[c as usize]);
            for i in 0..self.line {
                self.grid.put_at(c, self.row0 + i, BLOCK, col);
            }
        }

        // ---- the panels: chequerboards on leaning parallelograms ----
        let lamp = self.lamp;
        for side in [-1, 1] {
            for (p, panel) in self.panels.iter().enumerate() {
                // a waiting app holding this panel, or one just seen letting it go
                let mut held = None;
                if let Some(w) = apps.waiting.iter().find(|w| side_of(w.i) == side && panel_of(w.i) == p) {
                    held = Some((w.colour, apps.lit(w, now) as f64));
                } else if let Some(l) = apps.leaving.iter().find(|l| side_of(l.i) == side && panel_of(l.i) == p) {
                    let left = apps.left(l, now).max(0.0) as f64;
                    held = Some((l.colour, left * left));
                }
                let lift = held.map_or(0.0, |h| h.1);
                // the board as on the car most of the time (0); now and then, each panel in its turn,
                // it changes over to the other set of segments (1) and back
                let over = sstep(0.5, 0.95, (t * TAU / 26.0 - p as f64 * 1.1 - if side > 0 { 0.5 } else { 0.0 }).sin());
                for i in 0..panel.tall {
                    for q in 0..panel.wide {
                        let off = panel.start + q + panel.lean(i as f64);
                        let c = self.column(side, off);
                        if off > self.reach || c < 0 || c >= cols {
                            continue;
                        }
                        // the segment this cell is in, and its middle: one flat colour per segment
                        let (sx, sy) = (q / self.seg, i / panel.hs);
                        let mid = panel.start + ((sx as f64 + 0.5) * self.seg as f64 + panel.lean((sy as f64 + 0.5) * panel.hs as f64) as f64).round() as i32;
                        let cm = self.column(side, mid.min(self.reach)) as usize;
                        // the top row is lit at both corners
                        let first = (sx + lamp.up - 1 - sy) & 1 == 0;
                        let lit = if first { 1.0 - over } else { over };
                        // white heat rippling outwards through whatever is lit, a segment at a time
                        let heat = 0.42 * sstep(-0.1, 0.95, (t * 0.8 - mid as f64 * 0.14 / self.cq + (sy * panel.hs) as f64 * 0.3 / self.rq).sin());
                        // a held panel fills in: its dark glass lights up too, so it shows
                        // even when the app's colour is the lamp's own (a red app on the red lamp)
                        let glass = lamp.glass + 0.45 * lift.min(1.0);
                        let k = self.k[cm] * (glass + (1.0 + heat - glass) * lit) + 0.25 * lift * lit;
                        let mut colour = self.colour[cm];
                        if let Some((app, lift)) = held {
                            colour = mix(colour, app, lift.min(1.0));
                        }
                        let col = self.tone(colour, k);
                        self.grid.put_at(c, self.row0 - self.gap - 1 - i, BLOCK, col);
                    }
                }
            }
        }

        // ---- the road: the light again, upside down and drawn out, in broken streaks that sway ----
        if self.road {
            let (c0, c1) = ((self.mid_l - self.reach - 2).max(0), (self.mid_r + self.reach + 2).min(cols - 1));
            let d0 = (self.ground - self.row0) as f64 / self.rq; // the line's mirror image lies this far below the road's edge
            let depth = self.depth as f64;
            for d in 0..self.depth {
                let r = self.ground + d;
                if r >= rows {
                    break;
                }
                let df = d as f64;
                let sway = (1.7 * self.cq * (df / self.rq * 0.85 + t * 0.7).sin() * (0.25 + df / depth)).round() as i32;
                for c in c0..=c1 {
                    let cs = (c + sway).clamp(0, cols - 1);
                    let off = self.away(cs);
                    if off > self.reach {
                        continue;
                    }
                    let e = self.over[off as usize] / self.rq; // rows of panel over this column: their image lies below the line's
                    // the line's image, a short bright streak; under a panel a longer, fainter one
                    let below = df / self.rq - d0;
                    let line = if below < 0.0 { (below / 0.8).exp() } else { (-below / 3.5).exp() };
                    let board = if e > 0.0 && below > 1.0 {
                        0.55 * if below < e + 2.0 { 1.0 } else { (-(below - e - 2.0) / (3.0 + e)).exp() }
                    } else {
                        0.0
                    };
                    let level = self.k[cs as usize] * (0.62 * line).max(0.5 * board) * (1.0 - 0.55 * (df / depth));
                    let shimmer = 0.55 + 0.45 * (t * (0.5 + 1.3 * hash(c, r, 11)) + TAU * hash(c, r, 12)).sin();
                    let v = level * shimmer;
                    if v < 0.06 + 0.42 * hash(c, r, 13) {
                        continue;
                    }
                    let g = if v > 0.36 {
                        if e > 0.0 && below > 1.0 { '|' } else { '-' }
                    } else if v > 0.24 {
                        ':'
                    } else if v > 0.15 {
                        '\''
                    } else {
                        '.'
                    };
                    let col = self.tone(self.colour[cs as usize], 0.32 + 0.9 * v);
                    self.grid.put_at(c, r, g, col);
                }
            }
        }

        self.grid.draw_to(out, t as f32);
        // the waiting app the cursor is on
        let d = self.grid.dims();
        let places: Vec<(usize, &str)> = apps.waiting.iter().map(|w| (w.i, w.source.as_str())).collect();
        techy::over(look.cursor, d.h, &places, |p| self.place(p.0), 0.035).map(|p| p.1.to_string())
    }
}
