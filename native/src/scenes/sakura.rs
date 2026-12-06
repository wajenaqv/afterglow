//! Sakura (src/wallpapers/sakura.js): an old cherry limb reaching in from the
//! top right on a spring night, crossing the moon, with twigs hanging off it
//! in clusters of blossom. The wind is a steady breeze from the left broken by
//! gusts; the twigs sway on their parents and bend downwind in a gust, and
//! petals torn loose flutter down, turning as they fall (a petal face-on is an
//! o, tilted a bracket, edge-on a line at the angle it is turning).
//!
//! Reactions: a new message opens a blossom in the app's colour (it swells with
//! a flash, sheds a few petals in that colour and fades back over the
//! afterglow); every app with something waiting keeps one big blossom in its
//! colour, breathing, until you rest the cursor on it (it then drops its petals
//! and turns pink again); a flash lights the whole branch.
//!
//! Everything is a closed-form function of time (no simulation), laid out
//! into the grid of characters each frame.

use super::night::{Flags, Grid};
use super::techy::{Rgb, mixc, rgb64, scale};
use super::{Device, Look, Opts, Out, Painter, Target};
use crate::cpu::Frame;
use crate::apps::Fresh;
use crate::gpu::{FontSize, Gpu};
use crate::noise::{Seeded, hash, sstep};
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

type P2 = [f64; 2];

struct Palette {
    pale: Rgb,
    petal: Rgb,
    deep: Rgb,
    heart: Rgb,
    bark: Rgb,
    leaf: Rgb,
    moon: Rgb,
    anther: Rgb,
}
/// palettes.js SAKURA
fn palette(opts: &Opts) -> Palette {
    match opts.get("tint").map(String::as_str) {
        Some("cool") => Palette { pale: [0.9, 0.95, 1.0], petal: [0.72, 0.82, 1.0], deep: [0.5, 0.58, 0.95], heart: [0.6, 0.55, 1.0], bark: [0.45, 0.48, 0.58], leaf: [0.3, 0.48, 0.45], moon: [0.85, 0.92, 1.0], anther: [0.95, 0.97, 1.0] },
        Some("warm") => Palette { pale: [1.0, 0.9, 0.8], petal: [1.0, 0.68, 0.55], deep: [0.98, 0.45, 0.38], heart: [1.0, 0.5, 0.3], bark: [0.62, 0.42, 0.32], leaf: [0.5, 0.48, 0.2], moon: [1.0, 0.9, 0.75], anther: [1.0, 0.8, 0.4] },
        Some("grey") => Palette { pale: [0.95, 0.95, 0.95], petal: [0.78, 0.78, 0.8], deep: [0.55, 0.55, 0.58], heart: [0.7, 0.7, 0.72], bark: [0.42, 0.42, 0.42], leaf: [0.4, 0.4, 0.4], moon: [0.92, 0.92, 0.92], anther: [1.0, 1.0, 1.0] },
        Some("green") => Palette { pale: [0.8, 1.0, 0.9], petal: [0.3, 1.0, 0.6], deep: [0.15, 0.75, 0.45], heart: [0.5, 1.0, 0.75], bark: [0.3, 0.56, 0.43], leaf: [0.2, 0.6, 0.4], moon: [0.75, 1.0, 0.86], anther: [0.85, 1.0, 0.7] },
        _ => Palette { pale: [1.0, 0.86, 0.92], petal: [1.0, 0.62, 0.78], deep: [0.95, 0.36, 0.56], heart: [1.0, 0.4, 0.55], bark: [0.5, 0.34, 0.36], leaf: [0.42, 0.48, 0.22], moon: [0.85, 0.88, 0.95], anther: [1.0, 0.84, 0.5] },
    }
}

fn clamp01(v: f64) -> f64 {
    v.clamp(0.0, 1.0)
}

// ---- wind: a breeze from the left, and three gusts every GP seconds ----
// A gust is a raised-cosine bump, so how far it has pushed things (its
// integral) has a closed form: petals can be placed at any moment directly.
const GP: f64 = 24.0;
const GUSTS: [[f64; 3]; 3] = [[3.0, 2.4, 1.0], [10.0, 3.6, 1.5], [17.5, 2.2, 0.9]]; // start, duration, strength
fn gust(t: f64) -> f64 {
    let tc = t - (t / GP).floor() * GP;
    GUSTS.iter().map(|[s, d, a]| {
        let x = (tc - s) / d;
        a * if x <= 0.0 || x >= 1.0 { 0.0 } else { (1.0 - (TAU * x).cos()) / 2.0 }
    }).sum()
}
/// The integral of gust() from 0 to t
fn gust_int(t: f64) -> f64 {
    let n = (t / GP).floor();
    let tc = t - n * GP;
    GUSTS.iter().map(|[s, d, a]| {
        let x = (tc - s) / d;
        a * d * (n + if x <= 0.0 { 0.0 } else if x >= 1.0 { 1.0 } else { x - (TAU * x).sin() / TAU })
    }).sum()
}
/// How far the air has carried something since time 0, in screen heights
fn drift(t: f64) -> f64 {
    0.012 * t - (0.007 / 0.31) * (0.31 * t).cos() + 0.055 * gust_int(t)
}

fn rot(x: f64, y: f64, a: f64) -> P2 {
    turn(x, y, [a.cos(), a.sin()])
}
/// rot with the angle's cosine and sine worked out once, for loops over cells
fn turn(x: f64, y: f64, [c, s]: [f64; 2]) -> P2 {
    [x * c - y * s, x * s + y * c]
}

// ---- the tree, in design space: (0, 0) is the top-right corner, x runs left
// (negative), one unit is a screen height on a 16:9 screen ----
struct Branch {
    parent: Option<usize>,
    base: P2,
    pts: Vec<P2>,
    /// its girth at each point
    rad: Vec<f64>,
    // how it sways
    amp: f64,
    om: f64,
    ph: f64,
}
struct Flower {
    /// the branch it sits on
    b: usize,
    pos: P2,
    r: f64,
    rot: f64,
    /// seen at an angle: squashed by sq along the angle sqa
    sq: f64,
    sqa: f64,
    /// 0 blossom, 1 bud, 2 leaf
    kind: u8,
    ph: f64,
    white: f64,
    depth: Option<f64>,
    /// one of the big blossoms that can carry an app's colour
    slot: bool,
}

fn at(branches: &[Branch], i: usize, s: f64) -> P2 {
    let p = &branches[i].pts;
    let k = s * (p.len() - 1) as f64;
    let j = (k.floor() as usize).min(p.len() - 2);
    let f = k - j as f64;
    [p[j][0] + (p[j + 1][0] - p[j][0]) * f, p[j][1] + (p[j + 1][1] - p[j][1]) * f]
}
fn off(p: P2, dx: f64, dy: f64) -> P2 {
    [p[0] + dx, p[1] + dy]
}

/// The tree's random numbers, drawn in the web version's order so it grows the same
struct Dice(Seeded);
impl Dice {
    fn r(&mut self) -> f64 {
        self.0.next()
    }
    fn between(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.r()
    }
    fn normal(&mut self) -> f64 {
        let a = (-2.0 * (1.0 - self.r()).ln()).sqrt();
        a * (TAU * self.r()).cos()
    }
}

fn add(branches: &mut Vec<Branch>, d: &mut Dice, parent: Option<usize>, ctrl: [P2; 4], r0: f64, r1: f64, amp: f64, n: usize) -> usize {
    let pts: Vec<P2> = (0..n)
        .map(|i| {
            let s = i as f64 / (n - 1) as f64;
            let u = 1.0 - s;
            let w = [u * u * u, 3.0 * u * u * s, 3.0 * u * s * s, s * s * s];
            [0, 1].map(|k| w[0] * ctrl[0][k] + w[1] * ctrl[1][k] + w[2] * ctrl[2][k] + w[3] * ctrl[3][k])
        })
        .collect();
    // old wood is knotty: the girth swells and pinches along the limb
    let (k1, k2) = (d.between(0.0, TAU), d.between(0.0, TAU));
    let rad = (0..n).map(|i| (r0 + (r1 - r0) * i as f64 / (n - 1) as f64) * (1.0 + 0.13 * (i as f64 * 1.1 + k1).sin() + 0.08 * (i as f64 * 2.9 + k2).sin())).collect();
    let (om, ph) = (d.between(0.8, 1.3), d.between(0.0, TAU));
    branches.push(Branch { parent, base: pts[0], pts, rad, amp, om, ph });
    branches.len() - 1
}

fn cluster(branches: &[Branch], flowers: &mut Vec<Flower>, d: &mut Dice, i: usize, s: f64, n: usize, spread: f64, slot: bool) {
    let p = at(branches, i, s);
    if slot {
        let (rot, sq, sqa, ph, white) = (d.between(0.0, TAU), d.between(0.8, 1.0), d.between(0.0, PI), d.between(0.0, TAU), d.between(0.0, 0.5));
        flowers.push(Flower { b: i, pos: p, r: 0.034, rot, sq, sqa, kind: 0, ph, white, depth: Some(1.0), slot: true });
    }
    // a few separate blossoms, not a clump: each one is meant to be seen
    for _ in 0..n {
        let dx = d.normal() * spread;
        let dy = d.normal() * spread * 0.8;
        let (r, rot, sq, sqa, ph, white, depth) = (d.between(0.021, 0.029), d.between(0.0, TAU), d.between(0.6, 1.0), d.between(0.0, PI), d.between(0.0, TAU), d.r(), d.between(0.55, 1.0));
        flowers.push(Flower { b: i, pos: off(p, dx, dy), r, rot, sq, sqa, kind: 0, ph, white, depth: Some(depth), slot: false });
    }
    let buds = 1 + (d.r() * 2.0).floor() as usize;
    for _ in 0..buds {
        let dx = d.normal() * spread * 1.3;
        let dy = d.normal() * spread;
        let ph = d.between(0.0, TAU);
        flowers.push(Flower { b: i, pos: off(p, dx, dy), r: 0.0055, rot: 0.0, sq: 1.0, sqa: 0.0, kind: 1, ph, white: 0.0, depth: None, slot: false });
    }
    if d.r() < 0.25 {
        let dx = d.normal() * spread;
        let dy = d.normal() * spread;
        let (r, rot, ph) = (d.between(0.012, 0.017), d.between(0.0, TAU), d.between(0.0, TAU));
        flowers.push(Flower { b: i, pos: off(p, dx, dy), r, rot, sq: 1.0, sqa: 0.0, kind: 2, ph, white: 0.0, depth: None, slot: false });
    }
}

fn build_tree() -> (Vec<Branch>, Vec<Flower>, Vec<usize>) {
    let (mut br, mut fl) = (Vec::new(), Vec::new());
    let d = &mut Dice(Seeded::new(7));
    let main = add(&mut br, d, None, [[0.08, -0.03], [-0.3, 0.0], [-0.55, 0.3], [-0.98, 0.16]], 0.034, 0.009, 0.004, 30);
    let a = at(&br, main, 0.3);
    let upper = add(&mut br, d, Some(main), [a, off(a, -0.12, -0.05), off(a, -0.22, -0.08), off(a, -0.36, -0.16)], 0.016, 0.007, 0.01, 18);
    let a = at(&br, main, 0.62);
    let lower = add(&mut br, d, Some(main), [a, off(a, -0.05, 0.07), off(a, -0.12, 0.15), off(a, -0.24, 0.2)], 0.012, 0.005, 0.02, 18);
    let mut hangs = Vec::new();
    for [s, dx, dy, bend] in [[0.12, -0.04, 0.27, -0.02], [0.36, -0.1, 0.3, 0.03], [0.52, -0.06, 0.22, -0.03], [0.78, -0.09, 0.24, 0.02], [0.98, -0.16, 0.15, 0.05]] {
        let b = at(&br, main, s);
        hangs.push(add(&mut br, d, Some(main), [b, off(b, bend * 0.5, dy * 0.3), off(b, dx * 0.6, dy * 0.7), off(b, dx, dy)], 0.009, 0.003, 0.035, 18));
    }
    let ub = at(&br, upper, 0.55);
    let droop = add(&mut br, d, Some(upper), [ub, off(ub, -0.03, 0.04), off(ub, -0.06, 0.12), off(ub, -0.1, 0.18)], 0.006, 0.0025, 0.045, 18);
    let mut twigs = Vec::new();
    for &h in hangs.iter().chain([&droop, &lower]) {
        for _ in 0..2 {
            let s = d.between(0.35, 0.8);
            let b = at(&br, h, s);
            let side = if d.r() < 0.5 { -1.0 } else { 1.0 };
            let dx = side * d.between(0.025, 0.05);
            let down = d.between(0.05, 0.075);
            twigs.push(add(&mut br, d, Some(h), [b, off(b, dx * 0.4, 0.015), off(b, dx * 0.8, 0.04), off(b, dx, down)], 0.0035, 0.0018, 0.07, 10));
        }
    }
    for &h in &hangs {
        cluster(&br, &mut fl, d, h, 1.0, 2, 0.026, true);
        cluster(&br, &mut fl, d, h, 0.55, 2, 0.022, false);
    }
    cluster(&br, &mut fl, d, droop, 1.0, 2, 0.026, true);
    cluster(&br, &mut fl, d, lower, 1.0, 3, 0.026, false);
    cluster(&br, &mut fl, d, lower, 0.5, 1, 0.018, false);
    for &tw in &twigs {
        cluster(&br, &mut fl, d, tw, 1.0, 2, 0.02, false);
    }
    for s in [0.22, 0.45, 0.68, 0.88] {
        cluster(&br, &mut fl, d, main, s, 2, 0.022, false);
    }
    for s in [0.5, 0.85] {
        cluster(&br, &mut fl, d, upper, s, 2, 0.02, false);
    }
    // back to front: leaves and buds first, dim (far) blossoms before bright
    // ones, and the slot blossoms in front of their clusters (the sort keeps equal ones in order)
    fl.sort_by(|a, b| a.slot.cmp(&b.slot).then((a.kind == 0).cmp(&(b.kind == 0))).then(a.depth.unwrap_or(0.0).total_cmp(&b.depth.unwrap_or(0.0))));
    let slots = (0..fl.len()).filter(|&i| fl[i].slot).collect();
    (br, fl, slots)
}

// ---- falling petals: each one on its own closed-form path ----
const NP: usize = 70;
#[derive(Clone, Copy)]
struct Petal {
    s: f64,
    vf: f64,
    period: f64,
    off: f64,
    ax: f64,
    om: f64,
    ph: f64,
    th0: f64,
    thw: f64,
    fi0: f64,
    fiw: f64,
    q1: f64,
    q2: f64,
}
fn make_petals() -> Vec<Petal> {
    let d = &mut Dice(Seeded::new(23));
    (0..NP)
        .map(|_| {
            let u = d.r();
            let s = if u < 0.3 { d.between(0.45, 0.65) } else if u < 0.86 { d.between(0.85, 1.15) } else { d.between(1.5, 2.0) };
            let vf = d.between(0.045, 0.07);
            let period = 1.25 / (vf * s) + d.between(2.0, 6.0);
            let off = d.r() * period;
            let (ax, om, ph, th0) = (d.between(0.01, 0.03), TAU * d.between(0.25, 0.5), d.between(0.0, TAU), d.between(0.0, TAU));
            let side = if d.r() < 0.5 { -1.0 } else { 1.0 };
            let thw = side * d.between(2.0, 5.0);
            let (fi0, fiw, q1, q2) = (d.between(0.0, TAU), d.between(-1.2, 1.2), d.between(0.0, TAU), d.between(0.0, TAU));
            Petal { s, vf, period, off, ax, om, ph, th0, thw, fi0, fiw, q1, q2 }
        })
        .collect()
}
/// Where petal p, let go at (x0, y0) at time t0, is at time t: x, y, how it faces us, its turn
fn fall(p: &Petal, x0: f64, y0: f64, t0: f64, t: f64) -> [f64; 4] {
    let age = t - t0;
    let ease = sstep(0.0, 1.5, age);
    let x = x0 + p.s * (drift(t) - drift(t0)) + p.ax * p.s * ((p.om * age + p.ph).sin() - p.ph.sin()) + ease * 0.03 * p.s * (0.7 * age + p.q1).sin() * (0.23 * age + p.q2).sin();
    let y = y0 + p.s * p.vf * (age + (0.55 / (2.0 * p.om)) * ((2.0 * p.ph).cos() - (2.0 * (p.om * age + p.ph)).cos())) - p.s * 0.025 * (gust_int(t) - gust_int(t0));
    let c = (p.th0 + p.thw * age + 0.7 * (p.om * age + p.ph).sin()).cos();
    let fi = p.fi0 + p.fiw * age + 0.3 * (p.om * age).sin();
    [x, y, c, fi]
}
const EDGE: [char; 4] = ['-', '\\', '|', '/'];
/// `- \ | /` for a direction in degrees
fn edge(deg: f64) -> char {
    EDGE[((deg.rem_euclid(180.0) + 22.5) / 45.0).floor() as usize % 4]
}
/// A petal is one to three cells wide by depth (size 0 far, 1 middle, 2 near):
/// face-on a round "()", tilted it narrows to one side, edge-on a line
fn petal_glyph(c: f64, fi: f64, size: usize, h: f64) -> &'static str {
    let a = c.abs();
    if a > 0.72 {
        return ["o", "()", "(O)"][size];
    }
    if a > 0.3 {
        return if c > 0.0 { ["(", "(o", "(o."][size] } else { [")", "o)", ".o)"][size] };
    }
    match edge(fi.to_degrees() % 180.0) {
        '-' => [if h < 0.3 { "~" } else { "-" }, if h < 0.3 { "~-" } else { "--" }, "~--"][size],
        '\\' => "\\", // a petal edge-on at a slant is a thin line, one cell
        '|' => "|",
        _ => "/",
    }
}

/// The picture's measurements in screen heights
#[derive(Clone, Copy)]
struct Geo {
    cols: usize,
    rows: usize,
    cw: f64,
    ch: f64,
    /// the tree's scale and the screen's right edge
    sc: f64,
    rx: f64,
}
impl Geo {
    fn place(&self, p: P2) -> P2 {
        [self.rx + p[0] * self.sc, p[1] * self.sc]
    }
    /// The cells within a box around a point: columns c0..=c1, rows r0..=r1
    fn span(&self, x: f64, y: f64, rx: f64, ry: f64) -> [i64; 4] {
        [(((x - rx) / self.cw).floor() as i64).max(0), (((x + rx) / self.cw).floor() as i64).min(self.cols as i64 - 1), (((y - ry) / self.ch).floor() as i64).max(0), (((y + ry) / self.ch).floor() as i64).min(self.rows as i64 - 1)]
    }
    fn cell_of(&self, x: f64, y: f64) -> Option<usize> {
        let (c, r) = ((x / self.cw).floor(), (y / self.ch).floor());
        (c >= 0.0 && r >= 0.0 && (c as usize) < self.cols && (r as usize) < self.rows).then(|| r as usize * self.cols + c as usize)
    }
    /// The night lights the branch from below and the petals fade as they fall away from it
    fn lamp(&self, y: f64) -> f64 {
        0.35 + 0.85 * (-((y - 0.18 * self.sc) / 0.42).powi(2)).exp()
    }
}

/// A blossom's shape: un-squash the point (the blossom seen at an angle), then
/// five petals in polar form with deep gaps between them and a notch at each
/// tip. Returns distance outside the outline (negative inside), r, u (-0.5..0.5
/// across a petal), the outline's radius, the angle round the centre
/// (`sqa`: the cosine and sine of -f.sqa and of f.sqa)
fn petal_field(f: &Flower, sqa: &[[f64; 2]; 2], big: f64, dx: f64, dy: f64) -> [f64; 5] {
    let q = turn(dx, dy, sqa[0]);
    let [qx, qy] = turn(q[0] / f.sq, q[1], sqa[1]);
    let r = qx.hypot(qy);
    let angle = qy.atan2(qx);
    let u = (angle - f.rot) * 5.0 / TAU;
    let u = u - u.floor() - 0.5;
    let edge = big * (0.1 + 0.9 * (PI * u).cos().powf(0.7)) * (1.0 - 0.28 * (-(u / 0.06).powi(2)).exp());
    [r - edge, r, u, edge, angle]
}

/// A blossom opened by a message
struct Pulse {
    slot: usize,
    colour: Rgb,
    t0: f64,
    tau: f64,
}
/// Petals shaken loose
struct Burst {
    t0: f64,
    x: f64,
    y: f64,
    colour: Rgb,
    n: usize,
    seed: usize,
}

struct Sakura {
    grid: Grid,
    geo: Geo,
    pal: Palette,
    /// a still draws the scene at moment 41, whatever moment it is asked for
    /// (sakura.js frame(): S.time = STILL ? 41 : t)
    still: bool,
    moon: bool,
    branches: Vec<Branch>,
    flowers: Vec<Flower>,
    slots: Vec<usize>,
    petals: Vec<Petal>,
    /// each branch's sway: angle, origin x, y
    tr: Vec<[f64; 3]>,
    // per cell: the bark's coverage, direction, how far across the limb, top or underside
    bc: Vec<f32>,
    bd: Vec<u8>,
    bi: Vec<f32>,
    brim: Vec<f32>,
    /// per cell: the glow round blossoms and the moon
    halo: Vec<[f32; 3]>,
    /// the moon stays put: its cells (cell, glyph, brightness) and its glow, laid out once
    moon_cells: Vec<(usize, char, f64)>,
    moon_glow: Vec<(usize, f64)>,
    pulses: Vec<Pulse>,
    bursts: Vec<Burst>,
    last_pulse: HashMap<usize, f64>,
    fresh: Fresh,
    gone: Vec<u64>,
    seed: usize,
}

pub fn sakura(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    sakura_on(Some(gpu), to, opts)
}
/// The same drawn on the CPU
pub fn sakura_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(sakura_on(None, to, opts))
}

fn sakura_on(gpu: Device, to: Target, opts: &Opts) -> Box<dyn Painter> {
    // finer than the default: the blossoms read as texture, not as letters
    let font = FontSize { rows: 150.0, min: 5.0, max: 10.0, line: 1.02 }.free_in_still(opts);
    let grid = Grid::new(gpu, to, "sakura", font, ".:-=+*'`,~()oO\\|/v", Flags::default());
    let d = grid.dims();
    let aspect = (d.w / d.h) as f64;
    // a portrait screen gets a smaller branch across its whole width
    let geo = Geo { cols: grid.cols, rows: grid.rows, cw: (d.cw / d.h) as f64, ch: (d.ch / d.h) as f64, sc: (aspect / 1.15).min(1.0), rx: aspect };
    let n = geo.cols * geo.rows;
    let (branches, flowers, slots) = build_tree();
    Box::new(Sakura {
        grid,
        geo,
        pal: palette(opts),
        still: opts.contains_key("still"),
        moon: opts.get("moon").is_none_or(|v| v != "0"),
        branches,
        flowers,
        slots,
        petals: make_petals(),
        tr: Vec::new(),
        bc: vec![0.0; n],
        bd: vec![0; n],
        bi: vec![0.0; n],
        brim: vec![0.0; n],
        halo: vec![[0.0; 3]; n],
        moon_cells: Vec::new(),
        moon_glow: Vec::new(),
        pulses: Vec::new(),
        bursts: Vec::new(),
        last_pulse: HashMap::new(),
        fresh: Fresh::default(),
        gone: Vec::new(),
        seed: 0,
    })
}

impl Sakura {
    /// A design-space point on branch i, where the sway has taken it
    fn on_branch(&self, i: usize, p: P2) -> P2 {
        let [a, ox, oy] = self.tr[i];
        let base = self.branches[i].base;
        let q = rot(p[0] - base[0], p[1] - base[1], a);
        [q[0] + ox, q[1] + oy]
    }
    /// Each branch swings on its parent; gusts bend them all downwind (to the right)
    fn sway(&mut self, t: f64) {
        let g = gust(t - 0.3);
        self.tr.clear();
        for i in 0..self.branches.len() {
            let b = &self.branches[i];
            let a = b.amp * (0.6 * (b.om * t + b.ph).sin() + 0.4 * (1.9 * b.om * t + 2.0 * b.ph).sin()) * (1.0 + g) - b.amp * 2.0 * g;
            let entry = match b.parent {
                None => [a, b.base[0], b.base[1]],
                Some(parent) => {
                    let o = self.on_branch(parent, b.base);
                    [self.tr[parent][0] + a, o[0], o[1]]
                }
            };
            self.tr.push(entry);
        }
    }
    fn flower_at(&self, f: &Flower, t: f64) -> P2 {
        let p = self.on_branch(f.b, f.pos);
        let j = 0.0015 * (1.0 + gust(t));
        self.geo.place([p[0] + j * (3.1 * t + f.ph).sin(), p[1] + j * (2.7 * t + f.ph).cos()])
    }
    fn add_halo(&mut self, i: usize, col: Rgb, v: f64) {
        for q in 0..3 {
            self.halo[i][q] += (col[q] * v) as f32;
        }
    }
    fn shed(&mut self, slot: usize, colour: Rgb, n: usize, t: f64) {
        let [x, y] = self.flower_at(&self.flowers[slot], t);
        self.seed = (self.seed * 31 + 7919) % 1_000_000;
        self.bursts.push(Burst { t0: t, x, y, colour, n, seed: self.seed });
        if self.bursts.len() > 12 {
            self.bursts.remove(0);
        }
    }

    fn draw_moon(&mut self, light: f64) {
        if self.moon_cells.is_empty() {
            self.lay_out_moon();
        }
        for &(i, ch, b) in &self.moon_cells {
            self.grid.put(i, ch, scale(self.pal.moon, (0.2 + 0.38 * b) * light));
        }
        for k in 0..self.moon_glow.len() {
            let (i, v) = self.moon_glow[k];
            self.add_halo(i, self.pal.moon, v);
        }
    }
    fn lay_out_moon(&mut self) {
        const RAMP: [char; 6] = ['.', ':', '-', '=', '+', '*'];
        let g = self.geo;
        let [mx, my] = g.place([-0.4, 0.2]);
        let mr = 0.065 * g.sc;
        let [c0, c1, r0, r1] = g.span(mx, my, mr * 2.6, mr * 2.6);
        for r in r0..=r1 {
            for c in c0..=c1 {
                let (i, x, y) = (r as usize * g.cols + c as usize, (c as f64 + 0.5) * g.cw, (r as f64 + 0.5) * g.ch);
                let d = (x - mx).hypot(y - my);
                if d < mr {
                    let limb = (1.0 - (d / mr).powi(2)).sqrt();
                    let maria = sstep(0.4, 0.75, crate::noise::vnoise((x - mx) * (34.0 / g.sc) + 3.0, (y - my) * (34.0 / g.sc), 31));
                    // dim and finely textured, so the branch stands out against it
                    let b = (0.25 + 0.75 * limb.powf(0.6)) * (1.0 - 0.5 * maria);
                    let k = ((b * 4.2 + hash(c as i32, r as i32, 19) * 1.2).floor() as usize).min(RAMP.len() - 1);
                    self.moon_cells.push((i, RAMP[k], b));
                } else {
                    self.moon_glow.push((i, 0.22 * (-(d - mr) / (0.55 * mr)).exp()));
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_petal(&mut self, x: f64, y: f64, c: f64, fi: f64, s: f64, colour: Rgb, k: usize) {
        let g = self.geo;
        if g.cell_of(x, y).is_none() {
            return;
        }
        let a = c.abs();
        let fade = 1.0 - sstep(0.82, 1.04, y);
        let b = g.lamp(y) * (0.55 + 0.45 * a) * if s < 0.7 { 0.5 } else { 1.0 } * fade;
        if b < 0.06 {
            return;
        }
        let size = if s < 0.7 { 0 } else if s > 1.4 { 2 } else { 1 };
        let glint = (a - 0.92).max(0.0) * 1.6 * g.lamp(y);
        let col = colour.map(|v| v * b + glint);
        let glyph: Vec<char> = petal_glyph(c, fi, size, hash(k as i32, 7, 3)).chars().collect();
        let (c0, r) = ((x / g.cw).floor() as i64 - (glyph.len() >> 1) as i64, (y / g.ch).floor() as i64);
        for (n, &ch) in glyph.iter().enumerate() {
            let cc = c0 + n as i64;
            if cc >= 0 && cc < g.cols as i64 {
                self.grid.put(r as usize * g.cols + cc as usize, ch, col);
            }
        }
        if size == 2 {
            // close to the eye: a soft out-of-focus fringe above and below
            for n in 0..glyph.len() {
                for dr in [-1, 1] {
                    let (cc, rr) = (c0 + n as i64, r + dr);
                    if cc < 0 || cc >= g.cols as i64 || rr < 0 || rr >= g.rows as i64 {
                        continue;
                    }
                    let j = rr as usize * g.cols + cc as usize;
                    if !self.grid.has(j) {
                        self.grid.put(j, '.', scale(col, 0.3));
                    }
                }
            }
        }
    }
    fn fall_petals(&mut self, t: f64, far: bool) {
        for k in 0..NP {
            let p = self.petals[k];
            if (p.s < 0.7) != far {
                continue;
            }
            let n = ((t + p.off) / p.period).floor();
            let t0 = n * p.period - p.off;
            let n = n as i32;
            let [x0, y0] = if hash(k as i32, n, 1) < 0.45 {
                // shaken loose from a blossom on the branch
                let f = &self.flowers[(hash(k as i32, n, 2) * self.flowers.len() as f64).floor() as usize];
                self.geo.place(self.on_branch(f.b, f.pos))
            } else {
                [-0.3 + (self.geo.rx + 0.2) * hash(k as i32, n, 3), -0.04]
            };
            let [x, y, c, fi] = fall(&p, x0, y0, t0, t);
            if y > 1.06 || x > self.geo.rx + 0.05 {
                continue;
            }
            self.draw_petal(x, y, c, fi, p.s, self.pal.petal, k);
        }
    }
    fn burst_petals(&mut self, t: f64) {
        self.bursts.retain(|b| t - b.t0 < 30.0);
        for bi in 0..self.bursts.len() {
            let (t0, bx, by, colour, n, seed) = {
                let b = &self.bursts[bi];
                (b.t0, b.x, b.y, b.colour, b.n, b.seed)
            };
            for j in 0..n {
                let mut p = self.petals[(seed + j * 7) % NP];
                p.s = 0.9 + 0.2 * hash(seed as i32, j as i32, 4);
                let [x, y, c, fi] = fall(&p, bx + 0.01 * (hash(seed as i32, j as i32, 5) - 0.5), by, t0, t);
                if y > 1.06 {
                    continue;
                }
                self.draw_petal(x, y, c, fi, 1.0, mixc(colour, self.pal.petal, sstep(4.0, 14.0, t - t0)), seed + j);
            }
        }
    }

    fn draw_bark(&mut self, light: f64) {
        let g = self.geo;
        self.bc.fill(0.0);
        for i in 0..self.branches.len() {
            let pts: Vec<P2> = self.branches[i].pts.iter().map(|&p| g.place(self.on_branch(i, p))).collect();
            let b = &self.branches[i];
            for j in 0..pts.len() - 1 {
                let ([ax, ay], [bx, by]) = (pts[j], pts[j + 1]);
                let (dx, dy) = (bx - ax, by - ay);
                let l2 = if dx * dx + dy * dy == 0.0 { 1e-9 } else { dx * dx + dy * dy };
                let rmax = b.rad[j].max(b.rad[j + 1]) * g.sc;
                let reach = rmax.max(0.6 * g.ch) + g.cw;
                let dir = ((dy.atan2(dx).to_degrees().rem_euclid(180.0) + 22.5) / 45.0).floor() as u8 % 4;
                let [c0, c1, r0, r1] = g.span((ax + bx) / 2.0, (ay + by) / 2.0, dx.abs() / 2.0 + reach, dy.abs() / 2.0 + reach);
                for r in r0..=r1 {
                    for c in c0..=c1 {
                        let (i2, x, y) = (r as usize * g.cols + c as usize, (c as f64 + 0.5) * g.cw, (r as f64 + 0.5) * g.ch);
                        let h = clamp01(((x - ax) * dx + (y - ay) * dy) / l2);
                        let (vx, vy) = (x - ax - dx * h, y - ay - dy * h);
                        let d = vx.hypot(vy);
                        let rr = (b.rad[j] + (b.rad[j + 1] - b.rad[j]) * h) * g.sc;
                        let reff = rr.max(0.55 * g.ch);
                        let cov = clamp01((reff - d) / g.cw + 0.5);
                        if cov <= self.bc[i2] as f64 {
                            continue;
                        }
                        self.bc[i2] = cov as f32;
                        self.bd[i2] = dir;
                        self.bi[i2] = if rr > 1.5 * g.cw { (d / rr) as f32 } else { 1.0 };
                        self.brim[i2] = (-vy / reff).clamp(-1.0, 1.0) as f32; // +1 the top of the limb, -1 its underside
                    }
                }
            }
        }
        // Dark wood lit like a round limb: moonlight along the top edge, a pink
        // glow from the blossoms on the underside, grain lines running along the
        // branch, and the shadowed middle left sparse
        for i in 0..self.bc.len() {
            let cov = self.bc[i] as f64;
            if cov < 0.14 {
                continue;
            }
            let (side, dir, h) = (self.brim[i] as f64, self.bd[i] as usize, hash(i as i32, 0, 11));
            let (moon, under) = (sstep(0.3, 0.95, side), sstep(0.35, 0.95, -side) * 0.6);
            let twig = self.bi[i] == 1.0;
            let lit = if twig { 0.55 + 0.45 * moon } else { 0.18 + 0.9 * moon + 0.45 * under };
            let glyph = if twig {
                EDGE[dir]
            } else if lit < 0.22 {
                if h < 0.45 {
                    continue; // the shadowed heart of the limb: a sparse texture
                }
                if h < 0.75 { '.' } else { ':' }
            } else if lit > 0.7 && dir == 0 {
                '='
            } else {
                EDGE[dir]
            };
            let grain = 0.8 + 0.4 * hash(i as i32, 1, 12);
            let p = &self.pal;
            let col = [0, 1, 2].map(|k| (p.bark[k] * (0.45 + 0.4 * lit) + p.moon[k] * 0.5 * moon + p.petal[k] * 0.3 * under) * grain * (0.6 + 0.4 * cov) * light);
            self.grid.put(i, glyph, col);
        }
    }

    /// `lanterns`: the slot blossoms that carry a waiting app's colour
    fn draw_flowers(&mut self, t: f64, light: f64, lanterns: &[(usize, Rgb)]) {
        const WHITE: Rgb = [1.0, 1.0, 1.0];
        const PETAL_RAMP: [char; 6] = [' ', '.', ':', '-', '=', '+']; // the fill inside a petal, by brightness
        let g = self.geo;
        for idx in 0..self.flowers.len() {
            let [cx, cy] = self.flower_at(&self.flowers[idx], t);
            let f = &self.flowers[idx];
            let (ph, kind, frot, depth, white) = (f.ph, f.kind, f.rot, f.depth, f.white);
            let sqa = [[(-f.sqa).cos(), (-f.sqa).sin()], [f.sqa.cos(), f.sqa.sin()]];
            let mut big = f.r * g.sc;
            let (mut colour, mut glow, mut boost): (Option<Rgb>, f64, f64) = (None, 0.0, 1.0);
            let lan = lanterns.iter().find(|l| l.0 == idx);
            if let Some(l) = lan {
                colour = Some(l.1);
                glow = 0.55 + 0.25 * (t * TAU / 4.0 + ph).sin();
                boost = 0.95 + 0.2 * (t * TAU / 4.0 + ph).sin();
            }
            if let Some(pu) = self.pulses.iter().find(|p| p.slot == idx) {
                let age = t - pu.t0;
                let k = (-age / pu.tau).exp();
                colour = Some(mixc(colour.unwrap_or(self.pal.petal), pu.colour, k));
                if age < 0.8 {
                    big *= 1.0 + 0.3 * (PI * clamp01(age / 0.8)).sin();
                }
                boost *= 1.0 + 0.9 * (-age / 0.3).exp();
                glow = glow.max(0.8 * k);
            }
            let lamp = g.lamp(cy) * light * boost * if lan.is_some() { 1.35 } else { 1.0 }; // a waiting app's blossom stands out
            if kind == 1 {
                let [c0, c1, r0, r1] = g.span(cx, cy, big * 1.2, big * 1.4);
                for r in r0..=r1 {
                    for c in c0..=c1 {
                        let (x, y) = ((c as f64 + 0.5) * g.cw, (r as f64 + 0.5) * g.ch);
                        if ((x - cx) / 0.75).hypot(y - cy - big * 0.2) < big {
                            self.grid.put(r as usize * g.cols + c as usize, '*', scale(self.pal.deep, lamp * 0.9));
                        }
                    }
                }
                continue;
            }
            if kind == 2 {
                let [c0, c1, r0, r1] = g.span(cx, cy, big, big);
                let back = [(-frot).cos(), (-frot).sin()];
                for r in r0..=r1 {
                    for c in c0..=c1 {
                        let [u, v] = turn((c as f64 + 0.5) * g.cw - cx, (r as f64 + 0.5) * g.ch - cy, back);
                        if u > -big && u < big && v.abs() < 0.3 * big * ((u / big) * PI * 0.5).cos() {
                            self.grid.put(r as usize * g.cols + c as usize, 'v', scale(self.pal.leaf, lamp * 0.7));
                        }
                    }
                }
                continue;
            }
            let base = colour;
            let (reach, outside, halo_w, halo_a) = (big * (1.9 + glow), big + 0.5 * g.cw, 0.45 * big, (0.16 + glow) * lamp);
            let halo_col = base.unwrap_or(self.pal.petal);
            let dep = depth.unwrap_or(1.0);
            let [c0, c1, r0, r1] = g.span(cx, cy, reach, reach);
            for r in r0..=r1 {
                for c in c0..=c1 {
                    let (i, x, y) = (r as usize * g.cols + c as usize, (c as f64 + 0.5) * g.cw, (r as f64 + 0.5) * g.ch);
                    // Beyond the petal tips only the glow is left, and it only needs
                    // the distance (un-squashing only moves points outward)
                    let d = (x - cx).hypot(y - cy);
                    if d > outside {
                        if d < reach {
                            self.add_halo(i, halo_col, halo_a * (-(d - big) / halo_w).exp());
                        }
                        continue;
                    }
                    let f = &self.flowers[idx];
                    let [field, rad, u, edge_r, angle] = petal_field(f, &sqa, big, x - cx, y - cy);
                    let tone = clamp01(rad / edge_r);
                    if field >= 0.4 * g.cw {
                        self.add_halo(i, halo_col, (0.16 + glow) * (-field / (0.45 * big)).exp() * lamp);
                        continue;
                    }
                    let w = (angle / TAU) * 9.0 + ph;
                    let spoke = (w - (w + 0.5).floor()).abs() * (TAU / 9.0) * rad;
                    let p = &self.pal;
                    let (glyph, col) = if rad < 0.15 * big {
                        ('*', scale(base.map_or(p.heart, |b| mixc(b, WHITE, 0.15)), lamp * dep))
                    } else if rad > 0.22 * big && rad < 0.36 * big && spoke < 0.55 * g.cw {
                        // the ring of pollen around the centre
                        ('\'', scale(base.map_or(p.anther, |b| mixc(b, WHITE, 0.5)), lamp * dep))
                    } else if field > -0.85 * g.cw && rad > 0.3 * big {
                        // each petal's outline, drawn along the curve and caught by the light
                        let e = 0.3 * g.cw;
                        let fx = petal_field(f, &sqa, big, x - cx + e, y - cy)[0] - field;
                        let fy = petal_field(f, &sqa, big, x - cx, y - cy + e)[0] - field;
                        let rim = mixc(p.petal, p.pale, 0.35 + 0.65 * white * sstep(0.4, 1.0, tone));
                        (edge(fy.atan2(fx).to_degrees() + 90.0), scale(base.map_or(rim, |b| mixc(b, WHITE, 0.3)), lamp * dep * (0.75 + 0.35 * tone)))
                    } else {
                        // inside the petal: a soft fill, deeper pink at its base, a crease down its middle
                        let crease = 1.0 - 0.5 * (-(u / 0.08).powi(2)).exp();
                        let br = clamp01((0.5 + 0.5 * tone) * crease);
                        let pink = mixc(p.deep, p.petal, sstep(0.15, 0.7, tone));
                        (PETAL_RAMP[((br * 5.0 + 0.5).floor() as usize).clamp(2, 5)], scale(base.unwrap_or(pink), lamp * dep * (0.5 + 0.55 * br)))
                    };
                    self.grid.put(i, glyph, col);
                }
            }
        }
    }
}

/// The moment every still is drawn at (sakura.js: S.time = STILL || reduced ? 41 : t)
const STILL_AT: f64 = 41.0;

impl Painter for Sakura {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        self.frame(&mut Out::Gpu(gpu, target), look)
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        self.frame(&mut Out::Cpu(frame), look)
    }
}

impl Sakura {
    /// Work out this frame and draw it to `out`. Returns the waiting app under the cursor.
    fn frame(&mut self, out: &mut Out, look: &Look) -> Option<String> {
        let (t, apps) = (if self.still { STILL_AT } else { look.t }, look.apps);
        self.sway(t);
        // every waiting app keeps one of the big blossoms
        let lanterns: Vec<(usize, Rgb, &str)> = apps.waiting.iter().filter(|w| w.i < self.slots.len()).map(|w| (self.slots[w.i], rgb64(w.colour), w.source.as_str())).collect();
        // a message opens a blossom: the app's own, or the free one opened longest ago
        for m in self.fresh.messages(apps) {
            let slot = match lanterns.iter().find(|l| l.2 == m.source) {
                Some(l) => l.0,
                None => {
                    let free: Vec<usize> = self.slots.iter().copied().filter(|s| !lanterns.iter().any(|l| l.0 == *s)).collect();
                    let pool = if free.is_empty() { &self.slots } else { &free };
                    let last = |s: &usize| self.last_pulse.get(s).copied().unwrap_or(-1e9);
                    pool.iter().copied().fold(pool[0], |best, s| if last(&s) < last(&best) { s } else { best })
                }
            };
            let colour = rgb64(m.colour);
            self.last_pulse.insert(slot, t);
            self.pulses.retain(|p| p.slot != slot);
            self.pulses.push(Pulse { slot, colour, t0: t, tau: (m.tau / 3.0).max(1.0) });
            if self.pulses.len() > 4 {
                self.pulses.remove(0);
            }
            self.shed(slot, colour, 5, t);
        }
        // a blossom whose app was seen drops its petals
        for l in &apps.leaving {
            if !self.gone.contains(&l.t0.to_bits()) && l.i < self.slots.len() {
                self.shed(self.slots[l.i], rgb64(l.colour), 8, t);
            }
        }
        self.gone = apps.leaving.iter().map(|l| l.t0.to_bits()).collect();
        self.pulses.retain(|p| t - p.t0 < p.tau * 6.0);

        let flash = (1.0 - apps.flash_age(look.now) / 0.8).max(0.0);
        let light = 1.0 + 0.9 * flash;
        self.grid.clear();
        self.halo.fill([0.0; 3]);
        if self.moon {
            self.draw_moon(1.0 + 0.3 * flash);
        }
        self.fall_petals(t, true);
        self.draw_bark(light);
        let lit: Vec<(usize, Rgb)> = lanterns.iter().map(|l| (l.0, l.1)).collect();
        self.draw_flowers(t, light, &lit);
        // the glow around blossoms (and the moon): scattered dim dots on empty cells
        for i in 0..self.halo.len() {
            if self.grid.has(i) {
                continue;
            }
            let h = self.halo[i].map(|v| v as f64);
            let m = h[0].max(h[1]).max(h[2]);
            // (most cells have no glow: skip them before the dice)
            if m < 0.05 || m < 0.05 + 0.22 * hash(i as i32, 0, 17) {
                continue;
            }
            let k = m.min(1.0) / m * 0.55 * (m * 1.6).min(1.0);
            self.grid.put(i, if m > 0.32 { ':' } else { '.' }, scale(h, k));
        }
        self.fall_petals(t, false);
        self.burst_petals(t);
        self.grid.draw_to(out, t as f32);

        // the waiting app whose blossom the cursor is on
        let (x, y) = look.cursor?;
        let h = self.grid.dims().h;
        let (x, y) = ((x / h) as f64, (y / h) as f64);
        lanterns.iter().find(|l| {
            let f = &self.flowers[l.0];
            let [fx, fy] = self.flower_at(f, t);
            (x - fx).hypot(y - fy) < f.r * self.geo.sc * 1.6
        }).map(|l| l.2.to_string())
    }
}
