//! Murmuration: tens of thousands of starlings at dusk, flying as one shape
//! that folds, stretches, narrows to a waist and pours together again over a
//! low line of trees. The sun has just gone behind the trees and lights the
//! flock from there: every bird knows how much of the flock lies between it
//! and the sun, so the near side burns gold, the far side falls into blue
//! shadow and each fold shades the next. What is bright spills a soft glow
//! into the air behind the characters.
//!
//! Every bird is a point with its own place in a ball; the ball is turned, bent
//! and folded by a few slow waves. `Waves::place` here, `shape` in
//! murmuration.wgsl and `shape` in murmuration/cpu.rs are the same maths: keep
//! them in step (here it says where a waiting app's knot is).
//!
//! Reactions: a message ripples out through the flock in the app's colour and
//! fades behind; every waiting app keeps a knot of birds lit, the birds round it
//! a little dimmer: rest the cursor on it to mark it seen and it scatters into
//! the flock. A flash lights every bird.

mod cpu;

use super::night::{self, Flags, LIGHT_PASS};
use super::points::{GLYPHS, PointLight};
use super::{Device, Look, Opts, Painter, Target, techy};
use crate::cpu::Frame;
use crate::gpu::{CELLS, Dims, FULL, FontSize, Gpu, HALF, Layers, PassSpec, TexSpec};

const BIRDS: u32 = 48_000;
/// Characters big enough to read (the owner's pick of 180, 100 and 75 rows)
const FONT: FontSize = FontSize { rows: 100.0, min: 4.0, max: f32::INFINITY, line: 1.02 };
/// How fast the flock flies: at 1 the knots move too fast to rest a cursor on
const PACE: f64 = 0.6;
/// The light the birds spill into the air
const GLOW: f32 = 0.4;
/// Where the sun went down, share of the width (murmuration_sky.wgsl SUN_X)
const SUN_X: f64 = 0.7;
/// The air's picture is this many times finer than the cells, or the treetops turn to steps
const FINER: u32 = 3;
/// Knots and ripples at once: two rows of numbers each (points.rs SLOT holds 32)
const MARKS: usize = 12;
/// A knot's size, and how near two may come, in flock sizes
const KNOT: f64 = 0.062;
const APART: f64 = 0.17;
/// Seconds a seen app's knot takes to scatter
const SCATTER: f64 = 2.2;

/// Where in the ball the waiting apps' knots sit: spread along the flock's length
const KNOTS: [[f64; 2]; 8] = [[0.02, 0.0], [-0.5, 0.05], [0.52, -0.05], [-0.25, -0.1], [0.27, 0.1], [-0.76, 0.0], [0.78, 0.0], [-0.94, 0.0]];
fn knot(i: usize) -> [f64; 3] {
    let [x, y] = KNOTS[i % KNOTS.len()];
    [x, y, 0.0]
}

type Rgb = [f32; 3];
/// palettes.js FLOCK: the shadow, sunlit and brightest birds, the horizon and the sky above it
struct Palette {
    shade: Rgb,
    sun: Rgb,
    hot: Rgb,
    dusk: Rgb,
    sky: Rgb,
}
fn palette(opts: &Opts) -> Palette {
    let c = |r: u8, g: u8, b: u8| [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0];
    match opts.get("tint").map(String::as_str) {
        Some("cool") => Palette { shade: c(44, 70, 190), sun: c(92, 200, 245), hot: c(225, 248, 255), dusk: c(60, 150, 235), sky: c(50, 62, 160) },
        Some("warm") => Palette { shade: c(104, 58, 176), sun: c(255, 104, 150), hot: c(255, 208, 184), dusk: c(255, 104, 136), sky: c(116, 56, 134) },
        Some("grey") => Palette { shade: c(78, 86, 108), sun: c(205, 210, 222), hot: c(255, 255, 255), dusk: c(150, 156, 172), sky: c(74, 80, 98) },
        Some("green") => Palette { shade: c(14, 92, 66), sun: c(51, 255, 153), hot: c(214, 255, 234), dusk: c(40, 200, 120), sky: c(16, 84, 62) },
        _ => Palette { shade: c(58, 72, 178), sun: c(255, 124, 56), hot: c(255, 204, 120), dusk: c(255, 98, 36), sky: c(120, 62, 140) },
    }
}

/// The flock at a moment: its folds (from the clock), its size and its middle
struct Flock {
    t: f64,
    size: f64,
    cx: f64,
    cy: f64,
}
impl Flock {
    fn at(t: f64, aspect: f64) -> Flock {
        let drift = if aspect < 1.0 { 0.5 + 0.05 * (t * 0.045).sin() } else { 0.57 + 0.12 * (t * 0.045).sin() + 0.04 * (t * 0.11).sin() };
        // at its widest the flock is 1.13 screen heights across: smaller on a narrow screen
        let mut flock = Flock { t, size: (0.83 * aspect).min(1.0), cx: aspect * drift, cy: 0.42 + 0.06 * (t * 0.06 + 1.0).sin() + 0.025 * (t * 0.13).sin() };
        // kept off the screen's edges: how far it reaches either side, from points all over the ball
        let (mut left, mut right) = (0.0f64, 0.0f64);
        for i in 0..240 {
            let h = 1.0 - (2 * i + 1) as f64 / 240.0;
            let (s, a) = ((1.0 - h * h).sqrt(), i as f64 * 2.39996);
            let x = flock.from_middle([h, s * a.cos(), s * a.sin()]).0;
            (left, right) = (left.min(x), right.max(x));
        }
        let (lo, hi) = (0.03 * aspect - left, 0.97 * aspect - right);
        flock.cx = if lo > hi { (lo + hi) / 2.0 } else { flock.cx.clamp(lo, hi) };
        flock
    }

    /// A place in the ball on the screen, in screen heights from the flock's middle
    fn from_middle(&self, [qx, qy, qz]: [f64; 3]) -> (f64, f64) {
        let t = self.t;
        let n = (qx - 0.45 * (t * 0.061 + 1.0).sin()) / 0.34;
        let pinch = 1.0 - 0.62 * (0.5 + 0.5 * (t * 0.083).sin()) * (-n * n).exp();
        let (mut x, mut y, mut z) = (qx * (0.43 + 0.06 * (t * 0.09).sin()), qy * 0.19 * pinch, qz * 0.24 * pinch);
        y += 0.12 * (x * 6.0 - t * 0.23).sin();
        x += 0.07 * (y * 9.0 + t * 0.17 + 1.0).sin();
        z += 0.13 * (x * 6.5 + t * 0.19).sin();
        y += 0.055 * (z * 13.0 + x * 7.0 - t * 0.31).sin();
        x += 0.045 * (z * 11.0 - t * 0.27).sin();
        let (a, b) = (0.75 * (t * 0.053).sin(), -0.18 + 0.32 * (t * 0.041 + 2.0).sin());
        (x, z) = (x * a.cos() + z * a.sin(), z * a.cos() - x * a.sin());
        (x, y) = (x * b.cos() - y * b.sin(), x * b.sin() + y * b.cos());
        let k = self.size / (1.0 + 0.55 * z);
        (x * k, y * k)
    }

    /// Towards the sun from the flock: under the horizon, behind the flock
    fn sun(&self, aspect: f64) -> [f32; 4] {
        let (x, y, z) = (SUN_X * aspect - self.cx, 1.02 - self.cy, 0.35);
        let far = (x * x + y * y + z * z).sqrt();
        [(x / far) as f32, (y / far) as f32, (z / far) as f32, 0.0]
    }
}

/// Where the knots are, from the flock's middle: each follows its place in the
/// flock, and any two too close push each other off, so their colours never mix
#[derive(Default)]
struct Spots {
    at: Vec<(usize, (f64, f64))>,
    last: f64,
}
impl Spots {
    fn step(&mut self, flock: &Flock, held: &[usize], now: f64) {
        let follow = 1.0 - (-1.5 * (now - self.last).clamp(0.0, 0.1)).exp();
        self.last = now;
        self.at.retain(|(i, _)| held.contains(i));
        for &i in held {
            let (x, y) = flock.from_middle(knot(i));
            match self.at.iter_mut().find(|(k, _)| *k == i) {
                Some((_, at)) => *at = (at.0 + (x - at.0) * follow, at.1 + (y - at.1) * follow),
                None => self.at.push((i, (x, y))),
            }
        }
        for _ in 0..6 {
            for a in 0..self.at.len() {
                for b in a + 1..self.at.len() {
                    let ((ax, ay), (bx, by)) = (self.at[a].1, self.at[b].1);
                    let (dx, dy) = (if bx == ax { 1e-4 } else { bx - ax }, by - ay);
                    let d = dx.hypot(dy);
                    let push = (APART * flock.size - d) / 2.0;
                    if push > 0.0 {
                        let (px, py) = (dx / d * push, dy / d * push);
                        self.at[a].1 = (ax - px, ay - py);
                        self.at[b].1 = (bx + px, by + py);
                    }
                }
            }
        }
    }
    /// A waiting app's knot on the screen, in screen heights
    fn place(&self, flock: &Flock, i: usize) -> (f64, f64) {
        let (x, y) = self.at.iter().find(|(k, _)| *k == i).map_or((0.0, 0.0), |s| s.1);
        (flock.cx + x, flock.cy + y)
    }
}

/// A seen app's knot, scattering into the flock
struct Gone {
    i: usize,
    colour: Rgb,
    t0: f64,
}

struct Murmuration {
    dims: Dims,
    palette: Palette,
    spots: Spots,
    gone: Vec<Gone>,
    draws: Draws,
}
enum Draws {
    Gpu(Box<OnCard>),
    Cpu(Box<cpu::Picture>),
}
/// The graphics card's side: the birds' light, and the passes over it
struct OnCard {
    birds: PointLight,
    layers: Layers,
}

/// What a frame's drawing needs, worked out once for either renderer
struct Numbers {
    /// points.rs x[0]: a cell's size in screen heights, the grid
    first: [f32; 4],
    /// the birds' numbers (murmuration.wgsl)
    birds: Vec<[f32; 4]>,
    /// the picture's numbers (murmuration_sky.wgsl)
    sky: [[f32; 4]; 3],
    flash: f32,
}

pub fn murmuration(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    make(Some(gpu), to, opts)
}
pub fn murmuration_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(make(None, to, opts))
}
fn make(gpu: Device, to: Target, opts: &Opts) -> Box<dyn Painter> {
    let dims = Dims::new(to.px_w, to.px_h, to.dpr, FONT);
    let draws = match gpu {
        Some(gpu) => Draws::Gpu(Box::new(OnCard::new(gpu, to, dims))),
        None => Draws::Cpu(Box::new(cpu::Picture::new(dims))),
    };
    Box::new(Murmuration { dims, palette: palette(opts), spots: Spots::default(), gone: Vec::new(), draws })
}

impl OnCard {
    fn new(gpu: &Gpu, to: Target, dims: Dims) -> OnCard {
        let birds = PointLight::new(gpu, "murmuration", include_str!("murmuration.wgsl"), dims, 1);
        let head = night::consts(Flags { direct: true, ..Default::default() }, false) + &format!("const FINER = {FINER}.0;\n");
        let parts = [include_str!("../common.wgsl"), &head, include_str!("../night.wgsl"), include_str!("murmuration_sky.wgsl"), LIGHT_PASS];
        let air = TexSpec { size: Some((dims.cols * FINER, dims.rows * FINER)), format: HALF };
        // 0 the characters, 1 near (half blurred), 2 near, 3 wide (half blurred), 4 wide, 5 the air; 6 the birds' light
        let made = [TexSpec { size: None, format: FULL }, CELLS, CELLS, CELLS, CELLS, air];
        const BLEND: Option<u32> = Some(4);
        let passes = [
            PassSpec { entry: "fs_near_x", uniform: true, out: &[1], ins: &[(5, 6)], atlas: None, sampler: BLEND },
            PassSpec { entry: "fs_near_y", uniform: true, out: &[2], ins: &[(5, 1)], atlas: None, sampler: BLEND },
            PassSpec { entry: "fs_wide_x", uniform: true, out: &[3], ins: &[(5, 2)], atlas: None, sampler: BLEND },
            PassSpec { entry: "fs_wide_y", uniform: true, out: &[4], ins: &[(5, 3)], atlas: None, sampler: BLEND },
            PassSpec { entry: "fs_air", uniform: true, out: &[5], ins: &[(6, 2), (7, 4)], atlas: None, sampler: BLEND },
            PassSpec { entry: "fs_light", uniform: true, out: &[0], ins: &[(3, 6)], atlas: None, sampler: None },
            PassSpec { entry: "fs_picture", uniform: true, out: &[], ins: &[(1, 0), (8, 5)], atlas: Some(2), sampler: BLEND },
        ];
        let layers = Layers::new(gpu, to.format, dims, "murmuration", &parts, GLYPHS, &made, vec![birds.acc.clone()], &passes, night::X_LEN);
        OnCard { birds, layers }
    }
}

impl Painter for Murmuration {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        let (n, over) = self.frame(look);
        if let Draws::Gpu(card) = &mut self.draws {
            card.birds.add(gpu, n.first, &[(BIRDS, n.birds)]);
            card.layers.draw(gpu, target, look.t as f32, n.flash, 0.0, &n.sky);
        }
        over
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        let (n, over) = self.frame(look);
        if let Draws::Cpu(picture) = &mut self.draws {
            picture.draw(frame, n);
        }
        over
    }
}

impl Murmuration {
    /// Work out a frame: its numbers, and the waiting app under the cursor
    fn frame(&mut self, look: &Look) -> (Numbers, Option<String>) {
        let (now, apps, d) = (look.now, look.apps, self.dims);
        let aspect = (d.w / d.h) as f64;
        let flock = Flock::at(look.t * PACE, aspect);
        for l in &apps.leaving {
            if !self.gone.iter().any(|g| g.t0 == l.t0 && g.i == l.i) {
                self.gone.push(Gone { i: l.i, colour: l.colour, t0: l.t0 });
            }
        }
        // (kept a little past the end of `leaving`, or it would start again)
        self.gone.retain(|g| now - g.t0 < SCATTER.max(crate::apps::LEAVE) + 0.1);
        let mut held: Vec<usize> = apps.waiting.iter().map(|w| w.i).chain(self.gone.iter().map(|g| g.i)).collect();
        held.sort_unstable();
        held.dedup();
        self.spots.step(&flock, &held, now);

        // the marks: (place, reach, kind) and (colour, strength)
        let mut marks: Vec<[f32; 4]> = Vec::new();
        let mut mark = |x: f64, y: f64, reach: f64, ripple: bool, c: Rgb, strength: f32| {
            if strength > 0.01 && marks.len() < 2 * MARKS {
                marks.push([x as f32, y as f32, reach as f32, if ripple { 1.0 } else { 0.0 }]);
                marks.push([c[0], c[1], c[2], strength]);
            }
        };
        for m in &apps.messages {
            // from its app's own knot when it waits, else from one end of the flock
            let [x, y, _] = if m.i < 8 { knot(m.i) } else { [if m.i % 2 == 1 { 0.8 } else { -0.8 }, 0.0, 0.0] };
            mark(x, y, 0.42 * (now - m.t0), true, m.colour, apps.glow(m, now));
        }
        for w in &apps.waiting {
            let (x, y) = self.spots.place(&flock, w.i);
            mark(x, y, KNOT, false, w.colour, 1.25 * apps.lit(w, now));
        }
        for g in &self.gone {
            let (s, (x, y)) = (now - g.t0, self.spots.place(&flock, g.i));
            mark(x, y, KNOT + 0.12 * s, false, g.colour, 1.1 * (1.0 - crate::noise::smooth(0.0, SCATTER as f32, s as f32)));
        }

        let p = &self.palette;
        let flash = apps.flash(now);
        let gain = 0.1 * (d.cols * d.rows) as f64 / BIRDS as f64 * flock.size * flock.size * 1.78 / aspect;
        let wide = |c: Rgb, w: f32| [c[0], c[1], c[2], w];
        let mut birds = vec![
            [flock.t as f32, flock.size as f32, gain as f32, flash],
            [flock.cx as f32, flock.cy as f32, (marks.len() / 2) as f32, 0.0],
            flock.sun(aspect),
            wide(p.shade, 0.0),
            wide(p.sun, 0.0),
            wide(p.hot, 0.0),
        ];
        birds.extend(marks);
        // the glow is as wide on the screen whatever the characters' size, and as far across as down
        let (k, across) = (d.h / d.font_px / 180.0, d.ch / d.cw);
        let sky = [wide(p.dusk, GLOW), wide(p.sky, 0.0), [0.6 * k * across, 0.6 * k, 3.2 * k * across, 3.2 * k]];
        let first = [d.cw / d.h, d.ch / d.h, d.cols as f32, d.rows as f32];
        let over = techy::over(look.cursor, d.h, &apps.waiting, |w| self.spots.place(&flock, w.i), 0.08 * flock.size + 0.005).map(|w| w.source.clone());
        (Numbers { first, birds, sky, flash }, over)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The flock stays on the screen, landscape and portrait, over an hour
    #[test]
    fn the_flock_stays_on_the_screen() {
        for aspect in [21.0 / 9.0, 16.0 / 9.0, 1.0, 9.0 / 16.0] {
            for s in 0..720 {
                let f = Flock::at(s as f64 * 5.0 * PACE, aspect);
                for q in [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]] {
                    let x = f.cx + f.from_middle(q).0;
                    assert!((0.0..=aspect).contains(&x), "{aspect} at {s}: {x}");
                }
            }
        }
    }

    /// Five waiting apps' knots never come close enough to mix their colours
    #[test]
    fn knots_stay_apart() {
        let mut spots = Spots::default();
        let held: Vec<usize> = (0..5).collect();
        for s in 0..6000 {
            let now = s as f64 / 20.0;
            let f = Flock::at((20.0 + now) * PACE, 16.0 / 9.0);
            spots.step(&f, &held, now);
            for a in 0..held.len() {
                for b in a + 1..held.len() {
                    let (p, q) = (spots.at[a].1, spots.at[b].1);
                    assert!((p.0 - q.0).hypot(p.1 - q.1) > 0.8 * APART, "{a} and {b} at {now}");
                }
            }
        }
    }
}
