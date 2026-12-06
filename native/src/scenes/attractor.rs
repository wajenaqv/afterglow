//! Attractor (src/wallpapers/attractor.js): the veils of a strange attractor
//! (a Clifford map: the same two lines of trigonometry over and over).
//! Hundreds of thousands of points of light fall on thin folded sheets; the
//! numbers drift very slowly, so the folds breathe and slide without ever
//! jumping to another shape.
//!
//! Reactions: a short line put through the map a few times comes out as a long
//! thread lying exactly in the folds. A message is such a thread in the app's
//! colour, sliding along as it fades; every waiting app keeps one, breathing,
//! with a bright bead on it: rest the cursor on the bead to mark it seen. A
//! flash lights every fold.

use super::points::{Block, FIRST, Ink, LANES, Points};
use super::techy;
use super::{Device, Look, Opts, Out, Painter, Target};
use crate::cpu::Frame;
use crate::cpu::fast::{cos, sin};
use crate::gpu::Gpu;
use crate::noise::hash3;

const POINTS: u32 = 900_000;
const VEIL: f32 = 0.23;
const THREAD: f32 = 0.11;

/// A seen app's thread fading out (like a short message)
struct Gone {
    colour: [f32; 3],
    t0: f64,
    i: usize,
}

struct Attractor {
    points: Points,
    a: [f32; 3],
    b: [f32; 3],
    gone: Vec<Gone>,
    known: Vec<u64>,
}

fn c(r: u8, g: u8, b: u8) -> [f32; 3] {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
}

pub fn attractor(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    make(Some(gpu), to, opts)
}
pub fn attractor_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(make(None, to, opts))
}
fn make(gpu: Device, to: Target, opts: &Opts) -> Box<dyn Painter> {
    // palettes.js ATTRACTOR: the two hues it runs between
    let (a, b) = match opts.get("tint").map(String::as_str) {
        Some("cool") => (c(60, 130, 255), c(95, 240, 225)),
        Some("warm") => (c(255, 80, 95), c(255, 190, 90)),
        Some("grey") => (c(130, 138, 155), c(240, 242, 248)),
        Some("green") => (c(40, 190, 115), c(125, 255, 192)),
        _ => (c(70, 115, 255), c(255, 75, 165)),
    };
    // how the light turns into characters (?light=): b keeps the range, so a
    // veil's body sits mid-ramp and only folds reach the dense characters; c
    // adds an unsharp mask so the folds' bright edges stand out
    let ink = match opts.get("light").map(String::as_str) {
        Some("a") => FIRST,
        Some("c") => Ink { w: 0.125, k: 1.4, e: 0.8, g: 1.25, speck: 0.07, white: 0.75 },
        _ => Ink { w: 0.125, k: 0.0, e: 0.6, g: 1.2, speck: 0.07, white: 0.75 },
    };
    let points = Points::new(gpu, to, "attractor", false, include_str!("attractor.wgsl"), vertex, ink, 40).carrying(carry);
    Box::new(Attractor { points, a, b, gone: Vec::new(), known: Vec::new() })
}

/// This moment's shape: round one good, sparse set of numbers (further out it fills up into a disc)
struct Shape {
    map: [f64; 4],
    cs: f64,
    sn: f64,
    cx: f64,
    cy: f64,
    sx: f64,
    sy: f64,
}
impl Shape {
    fn at(t: f64, aspect: f64) -> Shape {
        let rot = 1.25 + 0.1 * (t * 0.02).sin();
        // as large as fits (it spans about 3.3 x 3.8 in its own units)
        let tall = aspect < 1.0;
        let s = (if tall { 0.27 } else { 0.235 } * aspect).min(0.245);
        Shape {
            map: [-1.62 + 0.035 * (t * 0.05).sin(), 1.7 + 0.03 * (t * 0.037 + 1.0).sin(), 0.68 + 0.05 * (t * 0.043 + 2.0).sin(), -0.85 + 0.04 * (t * 0.031).cos()],
            cs: rot.cos(),
            sn: rot.sin(),
            cx: aspect * if tall { 0.52 } else { 0.59 },
            cy: 0.5,
            sx: s * if tall { 1.0 } else { 1.25 },
            sy: s,
        }
    }
    fn step(&self, p: (f64, f64)) -> (f64, f64) {
        let [a, b, c, d] = self.map;
        ((a * p.1).sin() + c * (a * p.0).cos(), (b * p.0).sin() + d * (b * p.1).cos())
    }
    /// Where a waiting app's bead is on the screen
    fn bead(&self, i: usize) -> (f64, f64) {
        let h = i as f64 * 2.399;
        let mut p = (0.35 * h.cos(), 0.35 * h.sin());
        for _ in 0..4 {
            p = self.step(p);
        }
        (self.cx + (p.0 * self.cs - p.1 * self.sn) * self.sx, self.cy + (p.0 * self.sn + p.1 * self.cs) * self.sy)
    }
}

impl Painter for Attractor {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        self.frame(&mut Out::Gpu(gpu, target), look)
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        self.frame(&mut Out::Cpu(frame), look)
    }
}

impl Attractor {
    /// Work out a frame and draw it wherever it goes
    fn frame(&mut self, out: &mut Out, look: &Look) -> Option<String> {
        let (t, now, apps) = (look.t, look.now, look.apps);
        let d = self.points.dims;
        let shape = Shape::at(t, (d.w / d.h) as f64);
        let (_, ch) = self.points.cell();
        // a seen app's thread slides off as it fades
        for l in &apps.leaving {
            if !self.known.contains(&l.t0.to_bits()) {
                self.gone.push(Gone { colour: l.colour, t0: l.t0 - 0.5, i: l.i });
            }
        }
        self.known = apps.leaving.iter().map(|l| l.t0.to_bits()).collect();
        self.gone.retain(|g| now - g.t0 < 6.0);

        let flash = apps.flash(now);
        let head = |gain: f32, line: [f32; 4], thread: [f32; 4]| -> Vec<[f32; 4]> {
            vec![
                shape.map.map(|v| v as f32),
                [shape.cs as f32, shape.sn as f32, t as f32, gain],
                [shape.cx as f32, shape.cy as f32, shape.sx as f32, shape.sy as f32],
                [self.a[0], self.a[1], self.a[2], 0.0],
                [self.b[0], self.b[1], self.b[2], 0.0],
                line,
                thread,
                [4.0, 0.0, 0.0, 0.0],
            ]
        };
        let veil = (VEIL * (1.0 + 1.2 * flash) * (d.cols * d.rows) as f32 / POINTS as f32) * (0.06 / (shape.sx * shape.sy) as f32) * 0.9;
        let mut draws = vec![(POINTS, head(veil, [0.0; 4], [0.0; 4]))];
        // threads: a short line from (x, y) towards (dx, dy), put through the map four times
        let mut thread = |x: f64, y: f64, dx: f64, dy: f64, k: f32, colour: [f32; 3], bead: bool| {
            let n = if bead { 500.0 } else { 5000.0 };
            let gain = (THREAD * k * 5000.0 / n) * if bead { 0.35 } else { 1.0 } * (0.0076 / ch);
            draws.push((n as u32, head(gain, [x as f32, y as f32, dx as f32, dy as f32], [colour[0], colour[1], colour[2], n])));
        };
        for w in &apps.waiting {
            let (k, h) = (apps.lit(w, now), w.i as f64 * 2.399);
            let (x, y) = (0.35 * h.cos(), 0.35 * h.sin());
            thread(x, y, (h + 1.0).cos() * 0.09, (h + 1.0).sin() * 0.09, k, w.colour, false);
            thread(x, y, 0.0035, 0.0025, k * 1.2, w.colour, true);
        }
        let mut message = |i: usize, s: f64, glow: f32, colour: [f32; 3]| {
            let (h, slide) = (i as f64 * 2.399 + 0.3, 0.05 * s);
            thread(0.35 * h.cos() + slide * (h + 1.0).cos(), 0.35 * h.sin() + slide * (h + 1.0).sin(), (h + 1.0).cos() * 0.16, (h + 1.0).sin() * 0.16, 1.3 * glow, colour, false);
        };
        for m in &apps.messages {
            message(m.i, now - m.t0, apps.glow(m, now), m.colour);
        }
        for g in &self.gone {
            let s = now - g.t0;
            message(g.i, s, ((s / 0.5).min(1.0) * (-(s / 2.0).powf(1.5)).exp()) as f32, g.colour);
        }
        self.points.draw(out, t as f32, &draws);
        techy::over(look.cursor, d.h, &apps.waiting, |w| shape.bead(w.i), 0.06).map(|w| w.source.clone())
    }
}

/// Points (attractor.wgsl `vs_point`, the same maths in Rust for the CPU): a
/// thread's point goes from its place on a short line through the map a few
/// times; a veil's starts at its own fixed random spot and goes through it
/// some twenty times, coloured by its last step. Eight points side by side.
fn vertex(first: u32, x: &[[f32; 4]], out: &mut Block) {
    let m = x[1];
    let gain = x[2][3];
    let thread = x[7];
    // the map, sine and cosine done the fast way (cpu::fast) so the loops below run eight points at once
    let amap = |px: f32, py: f32| (sin(m[0] * py) + m[2] * cos(m[0] * px), sin(m[1] * px) + m[3] * cos(m[1] * py));
    let (mut px, mut py) = ([0f32; LANES], [0f32; LANES]);
    let id = |l: usize| first as i32 + l as i32;
    if thread[3] > 0.5 {
        for l in 0..LANES {
            let along = (id(l) as f32 + 0.5) / thread[3] - 0.5;
            (px[l], py[l]) = (x[6][0] + x[6][2] * along, x[6][1] + x[6][3] * along);
        }
        for _ in 0..(x[8][0] + 0.5) as i32 {
            for l in 0..LANES {
                (px[l], py[l]) = amap(px[l], py[l]);
            }
        }
        out.r = [thread[0] * gain; LANES];
        out.g = [thread[1] * gain; LANES];
        out.b = [thread[2] * gain; LANES];
    } else {
        // each point's start, and how many steps it takes (15 to 22)
        let mut steps = [0f32; LANES];
        for l in 0..LANES {
            (px[l], py[l]) = (hash3(id(l), 1, 0) * 2.0 - 1.0, hash3(id(l), 2, 0) * 2.0 - 1.0);
            steps[l] = (15 + id(l) % 8) as f32;
        }
        // all of them step 22 times; a point that is done keeps where it was
        // (and where it was the step before: `wx`, `wy`). The keeping is a blend
        // by 1 or 0 rather than an `if`, which keeps the loop running eight
        // points at once (with an `if` it ran half as fast).
        let (mut wx, mut wy) = (px, py);
        for k in 0..22 {
            for l in 0..LANES {
                let (nx, ny) = amap(px[l], py[l]);
                let go = if (k as f32) < steps[l] { 1.0 } else { 0.0 };
                wx[l] += go * (px[l] - wx[l]);
                wy[l] += go * (py[l] - wy[l]);
                px[l] += go * (nx - px[l]);
                py[l] += go * (ny - py[l]);
            }
        }
        let (a, b) = (x[4], x[5]);
        for l in 0..LANES {
            let h = 0.5 + 0.5 * sin(1.1 * (px[l] - wx[l]) + 0.7 * (py[l] - wy[l]) + 0.03 * x[2][2]);
            out.r[l] = (a[0] + (b[0] - a[0]) * h) * gain;
            out.g[l] = (a[1] + (b[1] - a[1]) * h) * gain;
            out.b[l] = (a[2] + (b[2] - a[2]) * h) * gain;
        }
    }
    let (rot, at) = (x[2], x[3]);
    for l in 0..LANES {
        out.x[l] = at[0] + (px[l] * rot[0] - py[l] * rot[1]) * at[2];
        out.y[l] = at[1] + (px[l] * rot[1] + py[l] * rot[0]) * at[3];
    }
}

/// The veil on the CPU with its points kept between frames (DEC-2, `Carry`):
/// a point already on the veil goes through the map once a frame, as the
/// shape slowly drifts, instead of the 15 to 22 times from its start that
/// `vertex` takes. The veil is the same: the points stay on it either way, and
/// each is coloured by its last step. `fresh` (the first frame, every still):
/// worked out in full, exactly as `vertex` does.
fn carry(first: u32, x: &[[f32; 4]], kept: &mut [[f32; 4]; LANES], fresh: bool, out: &mut Block) {
    if fresh {
        vertex(first, x, out);
        // vertex() doesn't hand back where each point was: work them out again
        // (once, on the first frame only)
        let m = x[1];
        let amap = |px: f32, py: f32| (sin(m[0] * py) + m[2] * cos(m[0] * px), sin(m[1] * px) + m[3] * cos(m[1] * py));
        for (l, k) in kept.iter_mut().enumerate() {
            let id = first as i32 + l as i32;
            let (mut px, mut py) = (hash3(id, 1, 0) * 2.0 - 1.0, hash3(id, 2, 0) * 2.0 - 1.0);
            let (mut wx, mut wy) = (px, py);
            for _ in 0..15 + id % 8 {
                (wx, wy) = (px, py);
                (px, py) = amap(px, py);
            }
            *k = [px, py, wx, wy];
        }
        return;
    }
    let m = x[1];
    let (mut px, mut py, mut wx, mut wy) = ([0f32; LANES], [0f32; LANES], [0f32; LANES], [0f32; LANES]);
    for l in 0..LANES {
        // one more step: where it was is the last step's end
        let [x0, y0, _, _] = kept[l];
        (wx[l], wy[l]) = (x0, y0);
        (px[l], py[l]) = (sin(m[0] * y0) + m[2] * cos(m[0] * x0), sin(m[1] * x0) + m[3] * cos(m[1] * y0));
        kept[l] = [px[l], py[l], wx[l], wy[l]];
    }
    let (gain, a, b, rot, at) = (x[2][3], x[4], x[5], x[2], x[3]);
    for l in 0..LANES {
        let h = 0.5 + 0.5 * sin(1.1 * (px[l] - wx[l]) + 0.7 * (py[l] - wy[l]) + 0.03 * x[2][2]);
        out.r[l] = (a[0] + (b[0] - a[0]) * h) * gain;
        out.g[l] = (a[1] + (b[1] - a[1]) * h) * gain;
        out.b[l] = (a[2] + (b[2] - a[2]) * h) * gain;
        out.x[l] = at[0] + (px[l] * rot[0] - py[l] * rot[1]) * at[2];
        out.y[l] = at[1] + (px[l] * rot[1] + py[l] * rot[0]) * at[3];
    }
}
