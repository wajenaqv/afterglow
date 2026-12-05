//! Constellation (src/wallpapers/constellation.js): cats in the stars. On a
//! quiet starfield with a faint band of milky way, stars gather somewhere in
//! the sky until they make a small cat: sitting, asleep, a loaf, peeking over
//! the horizon, reaching for a star, trotting, stretching, with a ball of
//! yarn, or two with their tails in a heart. There are no lines: the cat is
//! stardust, with a few bright stars at the ears, paws and tail, and its eyes
//! are stars. Its name appears underneath, it holds a while, dissolves, and
//! the next gathers somewhere else. Now and then two gather at once.
//!
//! Hover: sweep the cursor quickly across the sky and a shooting star streaks
//! off the way it was going (at most one every couple of seconds).
//!
//! Reactions: a new message is a shooting star in the app's colour whose trail
//! lingers and fades over the afterglow; every app with something waiting is a
//! bright star in its colour, twinkling in the upper sky, until you rest the
//! cursor on it (it then shoots off); a flash lights up every star.

use super::night::{Flags, Grid};
use super::radar::DEFAULT_FONT;
use super::techy::{self, Rgb, rgb64, scale};
use super::{Device, Look, Opts, Out, Painter, Target};
use crate::cpu::Frame;
use crate::apps::Fresh;
use crate::gpu::Gpu;
use crate::noise::{Seeded, hash, sstep};
use std::collections::HashSet;
use std::f64::consts::{PI, TAU};

type P2 = [f64; 2];

struct Palette {
    sky: Rgb,
    dust: Rgb,
    star: Rgb,
    bright: Rgb,
    label: Rgb,
}
const fn c(r: u8, g: u8, b: u8) -> Rgb {
    [r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0]
}
/// palettes.js CONSTELLATION
fn palette(opts: &Opts) -> Palette {
    match opts.get("tint").map(String::as_str) {
        Some("cool") => Palette { sky: c(0, 3, 8), dust: c(40, 80, 140), star: c(200, 230, 255), bright: c(225, 245, 255), label: c(90, 140, 190) },
        Some("warm") => Palette { sky: c(6, 2, 2), dust: c(130, 70, 60), star: c(255, 235, 210), bright: c(255, 225, 175), label: c(190, 135, 100) },
        Some("grey") => Palette { sky: c(3, 3, 3), dust: c(90, 90, 95), star: c(225, 225, 230), bright: c(250, 250, 250), label: c(130, 132, 138) },
        Some("green") => Palette { sky: c(0, 4, 2), dust: c(40, 110, 80), star: c(51, 255, 153), bright: c(255, 255, 255), label: c(77, 143, 110) },
        _ => Palette { sky: c(1, 2, 6), dust: c(70, 60, 130), star: c(225, 232, 255), bright: c(255, 244, 220), label: c(215, 170, 85) }, // the names in a chart's gold
    }
}
fn add(a: Rgb, b: Rgb, f: f64) -> Rgb {
    [a[0] + b[0] * f, a[1] + b[1] * f, a[2] + b[2] * f]
}
fn mix_white(c: Rgb, f: f64) -> Rgb {
    c.map(|v| v + (1.0 - v) * f)
}
fn frac(v: f64) -> f64 {
    v - v.floor()
}

// ---- the cats: outlines (x right, y down, about -1..1) the stars gather along ----
/// A head: round cheeks and two pointed ears
struct Head {
    x: f64,
    y: f64,
    r: f64,
    tilt: f64,
    strokes: Vec<Vec<P2>>,
    /// hides what is behind it
    mask: Vec<P2>,
    ears: [P2; 2],
}
impl Head {
    fn at(&self, p: P2) -> P2 {
        let (c, n) = (self.tilt.cos(), self.tilt.sin());
        [self.x + (p[0] * c - p[1] * n) * self.r, self.y + (p[0] * n + p[1] * c) * self.r]
    }
}
fn head(x: f64, y: f64, r: f64, tilt: f64) -> Head {
    let mut h = Head { x, y, r, tilt, strokes: Vec::new(), mask: Vec::new(), ears: [[0.0; 2]; 2] };
    let (l, t) = ([-0.8, -1.12], [0.8, -1.12]);
    let face = vec![[0.92, -0.28], [1.04, 0.16], [0.78, 0.6], [0.0, 0.82], [-0.78, 0.6], [-1.04, 0.16], [-0.92, -0.28]];
    // strokes join at the ear tips; a stroke of three or more points is a curve
    let strokes: Vec<Vec<P2>> = vec![vec![[-0.92, -0.28], l], vec![l, [-0.34, -0.74]], vec![[-0.34, -0.74], [0.0, -0.79], [0.34, -0.74]], vec![[0.34, -0.74], t], vec![t, [0.92, -0.28]], face.clone()];
    h.strokes = strokes.iter().map(|k| k.iter().map(|&p| h.at(p)).collect()).collect();
    h.mask = face.iter().chain(&[[-0.8, -1.05], [-0.34, -0.74], [0.34, -0.74], [0.8, -1.05]]).map(|&p| h.at(p)).collect();
    h.ears = [h.at(l), h.at(t)];
    h
}

#[derive(Clone, Copy, PartialEq)]
enum Eyes {
    None,
    /// they blink
    Open,
    Happy,
    Asleep,
}

/// One star of a cat
struct Dust {
    x: f64,
    y: f64,
    /// its own random number
    h: f64,
    /// when it appears, seconds
    at: f64,
    /// 0 dust, 1 a star with a small halo, 2 a bright one
    m: u8,
    gold: bool,
}

#[derive(Default)]
struct Pose {
    name: &'static str,
    heads: Vec<Head>,
    eyes: Option<Eyes>,
    body: Vec<Vec<P2>>,
    /// drawn over the head (paws)
    front: Vec<Vec<P2>>,
    /// strokes in the gold of the names
    gold: Vec<Vec<P2>>,
    /// the bright stars, besides the ears
    tips: Vec<P2>,
    zzz: Option<P2>,
    prize: Option<P2>,
    /// the head is hidden below this
    cut: Option<f64>,
    dust: Vec<Dust>,
}

fn poses() -> Vec<Pose> {
    let v = |p: &[P2]| p.to_vec();
    let sides = [-1.0, 1.0];
    vec![
        Pose {
            name: "felis sedens", // sitting up, tail curled
            heads: vec![head(0.0, -0.4, 0.52, 0.0)],
            eyes: Some(Eyes::Open),
            body: vec![v(&[[-0.34, -0.1], [-0.5, 0.36], [-0.5, 0.74], [-0.3, 0.92], [0.0, 0.93], [0.3, 0.92], [0.5, 0.74], [0.5, 0.36], [0.34, -0.1]]), v(&[[-0.13, 0.5], [-0.15, 0.91]]), v(&[[0.13, 0.5], [0.15, 0.91]]), v(&[[0.48, 0.8], [0.82, 0.84], [1.02, 0.62], [0.92, 0.36], [0.74, 0.44]])],
            tips: v(&[[-0.15, 0.91], [0.15, 0.91], [0.74, 0.44]]),
            ..Default::default()
        },
        Pose {
            name: "felis dormiens", // curled up asleep
            heads: vec![head(-0.45, 0.22, 0.45, -0.1)],
            eyes: Some(Eyes::Asleep),
            zzz: Some([-0.1, -0.6]),
            body: vec![v(&[[-0.5, 0.0], [-0.1, -0.36], [0.4, -0.42], [0.85, -0.16], [1.04, 0.28], [0.86, 0.62], [0.4, 0.8], [-0.15, 0.8], [-0.5, 0.7]]), v(&[[1.0, 0.42], [0.72, 0.5], [0.3, 0.5], [0.02, 0.42]]), v(&[[0.5, 0.06], [0.28, 0.24], [0.24, 0.5]])],
            tips: v(&[[0.02, 0.42], [0.4, -0.42]]),
            ..Default::default()
        },
        Pose {
            name: "felis panis", // a loaf
            heads: vec![head(-0.36, -0.22, 0.48, 0.0)],
            eyes: Some(Eyes::Happy),
            body: vec![v(&[[-0.2, -0.3], [0.3, -0.38], [0.8, -0.2], [1.04, 0.2], [0.98, 0.58], [0.6, 0.68], [0.0, 0.7], [-0.6, 0.68], [-0.96, 0.56], [-0.98, 0.2], [-0.7, 0.0]]), v(&[[-0.52, 0.66], [-0.38, 0.52], [-0.22, 0.54], [-0.14, 0.68]]), v(&[[1.0, 0.5], [0.72, 0.42], [0.5, 0.5]])],
            tips: v(&[[0.5, 0.5], [0.8, -0.2]]),
            ..Default::default()
        },
        Pose {
            name: "felis curiosa", // peeking over the horizon, paws on the edge
            heads: vec![head(0.0, 0.06, 0.72, 0.0)],
            eyes: Some(Eyes::Open),
            cut: Some(0.5),
            body: vec![v(&[[-1.35, 0.5], [-1.12, 0.5]]), v(&[[-0.62, 0.5], [0.62, 0.5]]), v(&[[1.12, 0.5], [1.35, 0.5]])],
            front: sides.iter().flat_map(|&m| vec![v(&[[1.12 * m, 0.5], [1.1 * m, 0.34], [0.87 * m, 0.24], [0.64 * m, 0.34], [0.62 * m, 0.5]]), v(&[[1.12 * m, 0.5], [1.06 * m, 0.64], [0.87 * m, 0.68], [0.68 * m, 0.64], [0.62 * m, 0.5]]), v(&[[0.95 * m, 0.52], [0.95 * m, 0.64]]), v(&[[0.79 * m, 0.52], [0.79 * m, 0.64]])]).collect(),
            tips: v(&[[-1.35, 0.5], [1.35, 0.5]]),
            ..Default::default()
        },
        Pose {
            name: "felis et stella", // reaching for a star
            heads: vec![head(-0.2, -0.3, 0.47, 0.16)],
            eyes: Some(Eyes::Open),
            prize: Some([0.94, -0.84]),
            body: vec![v(&[[-0.42, 0.0], [-0.6, 0.42], [-0.56, 0.78], [-0.3, 0.92], [0.2, 0.92], [0.46, 0.76], [0.44, 0.4], [0.3, 0.2]]), v(&[[0.1, 0.1], [0.4, 0.0], [0.62, -0.28], [0.74, -0.56], [0.9, -0.52], [0.86, -0.28], [0.66, 0.1], [0.3, 0.34]]), v(&[[-0.1, 0.55], [-0.1, 0.91]]), v(&[[-0.54, 0.8], [-0.88, 0.86], [-1.08, 0.62], [-1.0, 0.36], [-0.84, 0.42]])],
            tips: v(&[[-0.84, 0.42], [-0.1, 0.91]]),
            ..Default::default()
        },
        Pose {
            name: "felis ambulans", // a kitten trotting, tail up
            heads: vec![head(-0.52, -0.24, 0.46, 0.0)],
            eyes: Some(Eyes::Happy),
            body: vec![v(&[[-0.2, -0.1], [0.15, -0.02], [0.5, -0.1], [0.72, 0.1], [0.76, 0.4], [0.9, 0.66], [0.84, 0.78], [0.68, 0.74], [0.54, 0.46]]), v(&[[0.54, 0.46], [0.1, 0.5], [-0.32, 0.46]]), v(&[[-0.32, 0.46], [-0.5, 0.72], [-0.66, 0.78], [-0.74, 0.66], [-0.6, 0.44], [-0.58, 0.1]]), v(&[[-0.22, 0.48], [-0.16, 0.76], [-0.02, 0.77]]), v(&[[0.34, 0.48], [0.26, 0.76], [0.4, 0.77]]), v(&[[0.62, -0.02], [0.9, -0.26], [0.96, -0.64], [0.84, -0.92], [1.04, -1.0]])],
            tips: v(&[[1.04, -1.0], [-0.66, 0.78], [0.84, 0.78], [0.96, -0.64]]),
            ..Default::default()
        },
        Pose {
            name: "felis extensa", // the big stretch
            heads: vec![head(-0.62, 0.22, 0.4, -0.08)],
            eyes: Some(Eyes::Happy),
            body: vec![v(&[[-0.4, 0.06], [0.0, -0.04], [0.3, -0.36], [0.64, -0.56], [0.92, -0.36], [0.96, 0.06], [0.9, 0.44], [0.98, 0.74], [0.74, 0.78], [0.6, 0.5], [0.52, 0.2]]), v(&[[0.52, 0.2], [0.16, 0.36], [-0.2, 0.62]]), v(&[[-0.2, 0.62], [-0.7, 0.8], [-1.12, 0.78], [-1.14, 0.6], [-0.8, 0.56]]), v(&[[0.82, -0.48], [1.08, -0.72], [1.1, -1.02], [0.9, -1.12]])],
            tips: v(&[[0.9, -1.12], [-1.12, 0.78], [0.64, -0.56], [0.98, 0.74]]),
            ..Default::default()
        },
        Pose {
            name: "felis ludens", // with a ball of yarn
            heads: vec![head(-0.42, -0.22, 0.47, 0.1)],
            eyes: Some(Eyes::Open),
            body: vec![v(&[[-0.2, -0.1], [0.16, 0.06], [0.36, 0.4], [0.32, 0.76], [0.04, 0.88], [-0.5, 0.88], [-0.76, 0.72], [-0.74, 0.3], [-0.6, 0.0]]), v(&[[0.16, 0.2], [0.46, 0.22], [0.64, 0.38], [0.56, 0.54], [0.34, 0.54]]), v(&[[-0.36, 0.56], [-0.38, 0.87]]), v(&[[-0.72, 0.78], [-1.0, 0.8], [-1.14, 0.54], [-1.02, 0.32], [-0.9, 0.4]])],
            gold: vec![v(&[[0.96, 0.36], [1.24, 0.62], [0.96, 0.88], [0.68, 0.62], [0.96, 0.36]]), v(&[[0.78, 0.46], [1.0, 0.6], [1.06, 0.84]]), v(&[[0.76, 0.76], [0.98, 0.64], [1.18, 0.5]]), v(&[[1.12, 0.84], [1.28, 0.92], [1.42, 0.8]])],
            tips: v(&[[-0.9, 0.4], [-0.38, 0.87]]),
            ..Default::default()
        },
        Pose {
            name: "felis amantes", // two from behind, tails in a heart
            heads: vec![head(-0.74, -0.2, 0.36, 0.0), head(0.74, -0.2, 0.36, 0.0)],
            body: sides.iter().map(|&m| v(&[[0.96 * m, -0.04], [1.14 * m, 0.4], [1.08 * m, 0.78], [0.74 * m, 0.88], [0.42 * m, 0.78], [0.38 * m, 0.4], [0.54 * m, -0.04]])).collect(),
            gold: sides.iter().flat_map(|&m| vec![v(&[[0.44 * m, 0.76], [0.2 * m, 0.86], [0.0, 0.7]]), v(&[[0.0, 0.7], [0.26 * m, 0.42], [0.3 * m, 0.16], [0.16 * m, 0.04], [0.0, 0.2]])]).collect(),
            tips: v(&[[0.0, 0.2], [0.0, 0.7]]),
            ..Default::default()
        },
    ]
}
/// The order they come in, so neighbours look different
const ORDER: [usize; 9] = [0, 1, 4, 3, 2, 5, 7, 6, 8];
const CYCLE: f64 = 23.0; // seconds per pose
const PAIR_EVERY: f64 = 0.28; // share of cycles that show two cats

fn inside(pts: &[P2], x: f64, y: f64) -> bool {
    let (mut on, mut j) = (false, pts.len() - 1);
    for i in 0..pts.len() {
        if (pts[i][1] > y) != (pts[j][1] > y) && x < (pts[j][0] - pts[i][0]) * (y - pts[i][1]) / (pts[j][1] - pts[i][1]) + pts[i][0] {
            on = !on;
        }
        j = i;
    }
    on
}
/// A smooth curve through the points (Catmull-Rom)
fn curve(pts: &[P2]) -> Vec<P2> {
    let n = pts.len();
    if n < 3 {
        return pts.to_vec();
    }
    let closed = (pts[0][0] - pts[n - 1][0]).hypot(pts[0][1] - pts[n - 1][1]) < 1e-6;
    let at = |i: i64| if closed { pts[((i + (n as i64 - 1) * 2) % (n as i64 - 1)) as usize] } else { pts[i.clamp(0, n as i64 - 1) as usize] };
    let mut out = Vec::new();
    for i in 0..n as i64 - 1 {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for k in 0..10 {
            let t = k as f64 / 10.0;
            out.push([0, 1].map(|q| 0.5 * (2.0 * b[q] + (c[q] - a[q]) * t + (2.0 * a[q] - 5.0 * b[q] + 4.0 * c[q] - d[q]) * t * t + (3.0 * b[q] - a[q] - 3.0 * c[q] + d[q]) * t * t * t)));
        }
    }
    out.push(pts[n - 1]);
    out
}
/// The stars of a cat at this screen size: along its strokes, about a row apart
fn gather(pose: &Pose, r: f64, cell_w: f64, cell_h: f64) -> Vec<Dust> {
    let mut dust: Vec<Dust> = Vec::new();
    let mut taken: HashSet<(i64, i64)> = HashSet::new();
    let paws: Vec<&Vec<P2>> = pose.front.iter().filter(|k| k.len() > 3).collect();
    let behind = |x: f64, y: f64| pose.heads.iter().any(|h| inside(&h.mask, x, y));
    let sunk = |x: f64, y: f64| pose.cut.is_some_and(|cut| y > cut - 0.02 || paws.iter().any(|m| inside(m, x, y)));
    let mut put = |x: f64, y: f64, h: f64, at: f64, m: u8, gold: bool| {
        // one star a cell
        if taken.insert(((x * r / cell_w + 0.5).floor() as i64, (y * r / cell_h + 0.5).floor() as i64)) {
            dust.push(Dust { x, y, h, at, m, gold });
        }
    };
    for (i, p) in pose.heads.iter().flat_map(|h| h.ears).chain(pose.tips.iter().copied()).enumerate() {
        put(p[0], p[1], hash(i as i32, 3, 4), 0.25 * i as f64, 2, false);
    }
    // each stroke, what hides it (0 nothing, 1 sunk below the horizon, 2 behind a head), and whether it is gold
    let mut strokes: Vec<(&Vec<P2>, u8, bool)> = Vec::new();
    strokes.extend(pose.heads.iter().flat_map(|h| &h.strokes).map(|k| (k, 1, false)));
    strokes.extend(pose.body.iter().map(|k| (k, if pose.cut.is_some() { 0 } else { 2 }, false)));
    strokes.extend(pose.front.iter().map(|k| (k, 0, false)));
    strokes.extend(pose.gold.iter().map(|k| (k, 0, true)));
    let (gap, off) = (1.2 * cell_h / r, 0.22 * cell_h / r);
    for (q, &(k, hidden, gold)) in strokes.iter().enumerate() {
        let pts = curve(k);
        let mut len = vec![0.0];
        for i in 1..pts.len() {
            len.push(len[i - 1] + (pts[i][0] - pts[i - 1][0]).hypot(pts[i][1] - pts[i - 1][1]));
        }
        let total = len[len.len() - 1];
        let n = ((total / gap + 0.5).floor() as usize).max(1);
        let mut j = 1;
        for i in 0..=n {
            let d = total * i as f64 / n as f64;
            while j < pts.len() - 1 && len[j] < d {
                j += 1;
            }
            let seg = len[j] - len[j - 1];
            let t = (d - len[j - 1]) / if seg == 0.0 { 1.0 } else { seg };
            let h = hash((q * 50 + i) as i32, 7, 3);
            let x = pts[j - 1][0] + (pts[j][0] - pts[j - 1][0]) * t + (hash(q as i32, i as i32, 8) - 0.5) * 2.0 * off;
            let y = pts[j - 1][1] + (pts[j][1] - pts[j - 1][1]) * t + (hash(q as i32, i as i32, 9) - 0.5) * 2.0 * off;
            let gone = match hidden {
                1 => sunk(x, y),
                2 => behind(x, y),
                _ => false,
            };
            if !gone {
                put(x, y, h, 0.6 + (q as f64 / strokes.len() as f64) * 2.6 + i as f64 * 0.03, if h < 0.07 { 1 } else { 0 }, gold);
            }
        }
    }
    dust
}

// ---- light to colour: the night scenes' tone map ----
const RAMP: [char; 12] = [' ', '.', ':', '-', '=', '+', '*', 'o', 'O', '#', '%', '@'];
fn tone(col: Rgb) -> (f64, Rgb) {
    let l = 0.3 * col[0] + 0.59 * col[1] + 0.11 * col[2];
    let t = 1.0 - (-l * 2.2).exp();
    let top = col[0].max(col[1]).max(col[2]).max(1e-4);
    let (f, hot) = (0.3 + 0.85 * t, (t - 0.8).max(0.0) * 2.5);
    (t, col.map(|v| {
        let c = (v / top) * f;
        c + (1.0 - c) * hot * 0.6
    }))
}

/// A cat on screen right now
struct Cat {
    pose: usize,
    cx: f64,
    cy: f64,
    /// seconds in
    u: f64,
    fade: f64,
}

/// A shooting star
struct Shot {
    x: f64,
    y: f64,
    dx: f64,
    dy: f64,
    at: f64,
    colour: Rgb,
    speed: f64,
    /// seconds moving
    life: f64,
    tail: f64,
    /// how long the trail stays after the head stops (0: none)
    linger: f64,
}

struct Constellation {
    grid: Grid,
    pal: Palette,
    poses: Vec<Pose>,
    fixed: Option<usize>,
    anywhere: bool,
    fx: bool,
    /// a cat's size, the screen's aspect, a cell's size (screen heights)
    r: f64,
    aspect: f64,
    cell_w: f64,
    cell_h: f64,
    /// the cells that hold a background star: column, row, its random number, the milky way there, x, y
    sky: Vec<(i32, i32, f64, f64, f64, f64)>,
    shots: Vec<Shot>,
    last_sweep: f64,
    /// where the cursor was last frame, and when
    cursor_was: Option<(f32, f32, f64)>,
    fresh: Fresh,
    gone: Vec<u64>,
    dice: Seeded,
}

pub fn constellation(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    constellation_on(Some(gpu), to, opts)
}
/// The same drawn on the CPU
pub fn constellation_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(constellation_on(None, to, opts))
}

fn constellation_on(gpu: Device, to: Target, opts: &Opts) -> Box<dyn Painter> {
    let glyphs = r".:-=+*oO#%@|/\_'zABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let grid = Grid::new(gpu, to, "constellation", DEFAULT_FONT, glyphs, Flags::default());
    let d = grid.dims();
    let (aspect, cell_w, cell_h) = ((d.w / d.h) as f64, (d.cw / d.h) as f64, (d.ch / d.h) as f64);
    let size = opts.get("size").and_then(|s| s.parse::<f64>().ok()).map_or(1.0, |s| s.clamp(0.3, 2.5));
    let r = (aspect * 0.14).min(0.145) * size;
    let mut poses = poses();
    for p in &mut poses {
        p.dust = gather(p, r, cell_w, cell_h);
    }
    let mut sky = Vec::new();
    for row in 0..grid.rows as i32 {
        for col in 0..grid.cols as i32 {
            let (x, y) = ((col as f64 + 0.5) * cell_w, (row as f64 + 0.5) * cell_h);
            let band = (-((x * 0.45 + y - 0.25 - aspect * 0.2) / 0.22).powi(2)).exp(); // the milky way, thicker with stars
            let h = hash(col, row, 21);
            if h < 0.004 + 0.008 * band {
                sky.push((col, row, h, band, x, y));
            }
        }
    }
    let fixed = opts.get("pose").and_then(|p| ["sitting", "sleeping", "loaf", "peeking", "reaching", "walking", "stretching", "yarn", "pair"].iter().position(|n| n == p));
    Box::new(Constellation {
        grid,
        pal: palette(opts),
        poses,
        fixed,
        anywhere: opts.get("side").is_some_and(|s| s == "any"),
        fx: opts.get("fx").is_none_or(|v| v != "0"),
        r,
        aspect,
        cell_w,
        cell_h,
        sky,
        shots: Vec::new(),
        last_sweep: -1e9,
        cursor_was: None,
        fresh: Fresh::default(),
        gone: Vec::new(),
        dice: Seeded::new(1234),
    })
}

impl Constellation {
    /// Sky placement: each cat in a different part of the sky. The left fifth
    /// stays clear for desktop icons unless ?side=any
    fn spot(&self, fx: f64, fy: f64) -> (f64, f64) {
        let r = self.r;
        let left = if self.anywhere || self.aspect < 1.3 { 0.0 } else { self.aspect * 0.2 } + r * 1.45;
        let right = self.aspect - r * 1.45;
        let (top, bottom) = (r * 1.15 + 0.03, 1.0 - r * 0.9 - 0.07);
        (left + fx * (right - left).max(0.0), top + fy * (bottom - top).max(0.0))
    }
    /// The cats on screen right now, stepping round the sky by the golden
    /// ratio; every few cycles a second, different cat forms elsewhere at the same time
    fn current(&self, t: f64) -> Vec<Cat> {
        let k = (t / CYCLE).floor();
        let u = t - k * CYCLE;
        let fade = 1.0 - sstep(18.0, 21.5, u);
        let pick = |n: i64| self.fixed.unwrap_or(ORDER[n.rem_euclid(ORDER.len() as i64) as usize]);
        let (fx, fy) = (frac(k * 0.618 + 0.37), frac(k * 0.382 + 0.21));
        let (cx, cy) = self.spot(fx, fy);
        let mut cats = vec![Cat { pose: pick(k as i64), cx, cy, u, fade }];
        if self.fixed.is_none() && hash(k as i32, 7, 77) < PAIR_EVERY {
            let (cx, cy) = self.spot(frac(fx + 0.5), frac(fy + 0.45));
            cats.push(Cat { pose: pick(k as i64 + 3), cx, cy, u: u - 2.2, fade });
        }
        cats
    }
    fn to_cell(&self, x: f64, y: f64) -> (i32, i32) {
        ((x / self.cell_w).floor() as i32, (y / self.cell_h).floor() as i32)
    }
    /// A character in a colour through the tone map
    fn draw(&mut self, c: i32, r: i32, chr: char, col: Rgb) {
        self.grid.put_at(c, r, chr, tone(col).1);
    }
    /// A light-only cell: blank below a dithered cut-off, else a character by brightness
    fn light(&mut self, c: i32, r: i32, col: Rgb) {
        let (t, rgb) = tone(col);
        if t >= 0.045 + 0.06 * hash(c, r, 5) {
            self.grid.put_at(c, r, RAMP[((t * 11.0 + 0.5).floor() as usize).clamp(1, 11)], rgb);
        }
    }
    /// A star's soft halo, only where the sky is empty
    fn halo(&mut self, c0: i32, r0: i32, col: Rgb, power: f64, spread: f64) {
        let (cols, rows) = (self.grid.cols as i32, self.grid.rows as i32);
        for r in r0 - 3..=r0 + 3 {
            for c in c0 - 5..=c0 + 5 {
                if c < 0 || r < 0 || c >= cols || r >= rows || self.grid.has((r * cols + c) as usize) {
                    continue;
                }
                let g = power * (-(((c - c0) as f64 * self.cell_w).powi(2) + ((r - r0) as f64 * self.cell_h).powi(2)) / (spread * self.cell_h * self.cell_h)).exp();
                if g > 0.09 {
                    self.grid.put_at(c, r, if g > 0.3 { ':' } else { '.' }, scale(col, g));
                }
            }
        }
    }
    fn rays(&mut self, c: i32, r: i32, col: Rgb, k: f64) {
        for (x, y, g) in [(-1, 0, '-'), (1, 0, '-'), (0, -1, '\''), (0, 1, '\'')] {
            self.grid.put_at(c + x, r + y, g, scale(col, k));
        }
    }

    fn draw_sky(&mut self, t: f64, flash: f64) {
        for n in 0..self.sky.len() {
            let (c, r, h, band, x, y) = self.sky[n];
            let tw = 0.55 + 0.45 * (t * (0.4 + h * 300.0) + h * 900.0).sin();
            let mut col = add(self.pal.sky, self.pal.dust, 0.03 * band * (0.7 + 0.3 * (x * 23.0 + y * 31.0).sin()));
            col = add(col, self.pal.star, (0.12 + 0.5 * ((h * 250.0) % 1.0)) * tw * (1.0 + 2.5 * flash));
            let (tone_t, rgb) = tone(col);
            if tone_t >= 0.045 + 0.06 * hash(c, r, 5) || h < 0.0012 {
                self.grid.put_at(c, r, if h < 0.0012 { '+' } else { '.' }, rgb);
            }
        }
    }

    fn draw_cat(&mut self, cat: &Cat, t: f64, flash: f64) {
        let (u, fade, big) = (cat.u, cat.fade, self.r);
        if fade <= 0.0 || u <= 0.0 {
            return;
        }
        let place = |p: P2| (cat.cx + p[0] * big, cat.cy + p[1] * big);
        let lit = 1.0 + 0.6 * flash;
        let (bright, star, label) = (self.pal.bright, self.pal.star, self.pal.label);
        let warm = add(scale(bright, 0.6), label, 0.4); // the eyes
        let mut halos: Vec<(i32, i32, Rgb, f64, f64)> = Vec::new();
        for n in 0..self.poses[cat.pose].dust.len() {
            let p = &self.poses[cat.pose].dust[n];
            let (h, m, gold) = (p.h, p.m, p.gold);
            // in one after another, out one by one
            let a = sstep(0.0, 0.8, u - p.at) * (fade * 1.7 - h * 0.7).clamp(0.0, 1.0);
            if a <= 0.02 {
                continue;
            }
            let (px, py) = place([p.x, p.y]);
            let (c, r) = self.to_cell(px, py);
            let tw = 0.78 + 0.22 * (t * (0.8 + h * 2.0) + h * 40.0).sin();
            let col = if gold { label } else if m > 0 || h < 0.18 { bright } else { star };
            let k = a * tw * lit;
            if m == 2 {
                self.rays(c, r, bright, 0.6 * k);
            }
            let glyph = if m > 0 { '*' } else if h < 0.3 { '+' } else if h < 0.5 { ':' } else { '.' };
            self.grid.put_at(c, r, glyph, scale(col, k * if m > 0 || gold { 1.0 } else if h < 0.5 { 0.88 } else { 0.76 }));
            if m > 0 {
                halos.push((c, r, star, k * if m == 2 { 0.6 } else { 0.36 }, if m == 2 { 2.1 } else { 1.2 }));
            }
        }
        // the face: eyes and nose are stars
        let e = sstep(4.0, 5.2, u) * fade * lit;
        let (eyes, zzz, prize, name) = {
            let p = &self.poses[cat.pose];
            (p.eyes, p.zzz, p.prize, p.name)
        };
        if let (Some(eyes), true) = (eyes, e > 0.02) {
            let [left, right, nose] = [[-0.4, 0.06], [0.4, 0.06], [0.0, 0.36]].map(|p| self.poses[cat.pose].heads[0].at(p));
            let blink = eyes == Eyes::Open && (t + cat.cx * 7.0) % 5.3 < 0.2;
            for eye in [left, right] {
                let (x, y) = place(eye);
                let (c, r) = self.to_cell(x, y);
                if eyes == Eyes::Open && !blink {
                    self.rays(c, r, warm, 0.6 * e);
                    self.grid.put_at(c, r, '*', scale(warm, e));
                    halos.push((c, r, warm, 0.55 * e, 2.0));
                } else {
                    // shut: a little arc of faint stars
                    let arc = if eyes == Eyes::Happy { [(-2, 0, '.'), (-1, 0, '\''), (0, -1, '+'), (1, 0, '\''), (2, 0, '.')] } else { [(-2, 0, '\''), (-1, 0, '.'), (0, 0, '+'), (1, 0, '.'), (2, 0, '\'')] };
                    for (x, y, g) in arc {
                        self.grid.put_at(c + x, r + y, g, scale(warm, 0.85 * e));
                    }
                }
            }
            let (x, y) = place(nose);
            let (c, r) = self.to_cell(x, y);
            self.grid.put_at(c, r, '+', scale(warm, 0.7 * e));
        }
        for (c, r, col, power, spread) in halos {
            self.halo(c, r, col, power, spread);
        }
        if let Some(z) = zzz {
            for (n, g) in ['z', 'z', 'Z'].into_iter().enumerate() {
                let (x, y) = place([z[0] + n as f64 * 0.13, z[1] - n as f64 * 0.16]);
                let (c, r) = self.to_cell(x, y);
                let k = 0.35 + 0.4 * (0.5 + 0.5 * (t * 1.4 - n as f64 * 1.1).sin());
                if e > 0.02 {
                    self.grid.put_at(c, r, g, scale(label, k * e));
                }
            }
        }
        if let Some(p) = prize {
            let (x, y) = place(p);
            let (c, r) = self.to_cell(x, y);
            let k = sstep(0.0, 1.2, u) * fade * (0.88 + 0.12 * (t * 2.0).sin()) * lit;
            for (x, y, g) in [(-2, 0, '-'), (2, 0, '-'), (0, -2, '\''), (0, 2, '\'')] {
                self.grid.put_at(c + x, r + y, g, scale(bright, 0.4 * k));
            }
            self.rays(c, r, bright, 0.8 * k);
            self.grid.put_at(c, r, '*', scale(bright, k));
            self.halo(c, r, star, 0.7 * k, 3.0);
        }
        // its name, spaced out
        let la = sstep(5.5, 7.0, u) * fade;
        if la > 0.0 {
            let len = name.len() as i32 * 2 - 1;
            let (c, r) = self.to_cell(cat.cx, cat.cy + big + 0.03);
            for (i, ch) in name.to_uppercase().chars().enumerate() {
                if ch != ' ' {
                    self.draw(c - len / 2 + i as i32 * 2, r, ch, scale(label, la));
                }
            }
        }
    }

    fn draw_shots(&mut self, t: f64) {
        self.shots.retain(|s| t - s.at < s.life + s.linger * 4.0);
        for n in 0..self.shots.len() {
            let s = &self.shots[n];
            let (sx, sy, dx, dy, colour, tail) = (s.x, s.y, s.dx, s.dy, s.colour, s.tail);
            let age = t - s.at;
            let moving = age < s.life;
            let head = s.speed * age.min(s.life);
            // moving: bright, fading towards the end of its run; then (a message's
            // star) the trail lingers and fades away slowly: the afterglow
            let fade = if moving {
                if s.linger > 0.0 { 1.0 - 0.35 * (age / s.life) } else { 1.0 - age / s.life }
            } else {
                0.65 * (-(age - s.life) / s.linger).exp()
            };
            if fade < 0.02 || fade.is_nan() {
                continue;
            }
            let len = head.min(tail);
            // - | / \ by the slope of the line on screen (cells are taller than wide)
            let ang = dy.atan2(dx * (self.cell_h / self.cell_w) * 0.6);
            let a = if ang.abs() > PI / 2.0 { ang - ang.signum() * PI } else { ang }; // fold to -90..90
            let chr = if a.abs() < 0.4 { '-' } else if a.abs() > 1.17 { '|' } else if a < 0.0 { '/' } else { '\\' };
            let mut seen: Vec<(i32, i32)> = Vec::new();
            let mut d = 0.0;
            while d <= len {
                let cell = self.to_cell(sx + dx * (head - d), sy + dy * (head - d));
                if !seen.contains(&cell) {
                    seen.push(cell);
                    let along = 1.0 - d / tail; // bright at the head, fading down the tail
                    let is_head = d == 0.0 && moving;
                    self.draw(cell.0, cell.1, if is_head { '*' } else { chr }, scale(colour, if is_head { 1.8 } else { 1.2 * along } * fade));
                }
                d += self.cell_w * 0.6;
            }
        }
    }

    /// Where a waiting app's star sits in the upper sky
    fn lantern_spot(&self, i: usize) -> (f64, f64) {
        let (left, right) = (if self.anywhere || self.aspect < 1.3 { 0.06 } else { self.aspect * 0.22 }, self.aspect - 0.06);
        (left + frac(0.31 + i as f64 * 0.618) * (right - left), 0.07 + frac(0.17 + i as f64 * 0.382) * 0.26)
    }
    fn shoot(&mut self, shot: Shot) {
        self.shots.push(shot);
        if self.shots.len() > 6 {
            self.shots.remove(0);
        }
    }
}

impl Painter for Constellation {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        self.frame(&mut Out::Gpu(gpu, target), look)
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        self.frame(&mut Out::Cpu(frame), look)
    }
}

impl Constellation {
    /// Work out this frame and draw it to `out`. Returns the waiting app under the cursor.
    fn frame(&mut self, out: &mut Out, look: &Look) -> Option<String> {
        let (t, apps) = (look.t, look.apps);
        let h = self.grid.dims().h;
        // a quick sweep of the cursor: a shooting star the way it was going
        if let (true, Some((x, y))) = (self.fx, look.cursor) {
            if let Some((px, py, at)) = self.cursor_was {
                let dt = look.now - at;
                let (vx, vy) = (((x - px) as f64) / dt.max(1e-3), ((y - py) as f64) / dt.max(1e-3));
                let speed = vx.hypot(vy);
                if dt < 0.2 && speed > 1300.0 && t - self.last_sweep > 2.5 {
                    self.shoot(Shot { x: (x / h) as f64, y: (y / h) as f64, dx: vx / speed, dy: vy / speed, at: t, colour: self.pal.bright, speed: 1.1, life: 0.9, tail: 0.17, linger: 0.0 });
                    self.last_sweep = t;
                }
            }
        }
        self.cursor_was = look.cursor.map(|(x, y)| (x, y, look.now));
        // a message: a shooting star in the app's colour across the upper sky
        for m in self.fresh.messages(apps) {
            let right = self.dice.next() < 0.5;
            let left = if self.anywhere || self.aspect < 1.3 { 0.1 } else { self.aspect * 0.3 };
            let (x, y) = (left + self.dice.next() * (self.aspect - left - 0.1), 0.06 + self.dice.next() * 0.22);
            let a = if right { 0.35 } else { PI - 0.35 } + (self.dice.next() - 0.5) * 0.3;
            self.shoot(Shot { x, y, dx: a.cos(), dy: a.sin(), at: t, colour: mix_white(rgb64(m.colour), 0.15), speed: 0.45, life: 1.1, tail: 0.3, linger: (m.tau / 3.0).max(1.0) });
        }
        // a star that's been seen shoots off
        for l in &apps.leaving {
            if !self.gone.contains(&l.t0.to_bits()) {
                let (x, y) = self.lantern_spot(l.i);
                self.shots.push(Shot { x, y, dx: 0.8, dy: 0.6, at: t, colour: rgb64(l.colour), speed: 0.9, life: 0.8, tail: 0.15, linger: 0.0 });
            }
        }
        self.gone = apps.leaving.iter().map(|l| l.t0.to_bits()).collect();

        let flash = (1.0 - apps.flash_age(look.now) / 0.8).max(0.0);
        self.grid.clear();
        self.draw_sky(t, flash);
        for cat in self.current(t) {
            self.draw_cat(&cat, t, flash);
        }
        // waiting apps: a bright star each, in its colour
        for (n, w) in apps.waiting.iter().enumerate() {
            let (lx, ly) = self.lantern_spot(w.i);
            let (c0, r0) = self.to_cell(lx, ly);
            let colour = rgb64(w.colour);
            let breathe = 0.8 + 0.2 * (t * TAU / 4.0 + n as f64 * 1.7).sin();
            // a soft halo, then the star itself
            for r in r0 - 2..=r0 + 2 {
                for c in c0 - 4..=c0 + 4 {
                    if c == c0 && r == r0 {
                        continue;
                    }
                    let (x, y) = ((c as f64 + 0.5) * self.cell_w, (r as f64 + 0.5) * self.cell_h);
                    let g = 0.5 * breathe * (-((x - lx).powi(2) + ((y - ly) * 0.8).powi(2)) / 0.00012).exp();
                    if g > 0.03 {
                        self.light(c, r, scale(colour, g));
                    }
                }
            }
            self.draw(c0, r0, '*', scale(mix_white(colour, 0.3), 1.8 * breathe));
        }
        self.draw_shots(t);
        self.grid.draw_to(out, t as f32);
        techy::over(look.cursor, h, &apps.waiting, |w| self.lantern_spot(w.i), 0.035).map(|w| w.source.clone())
    }
}
