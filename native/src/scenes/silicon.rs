//! Silicon (src/wallpapers/silicon.js): a piece of electronics in solid glowing
//! copper, with signals running along its traces and the copper they pass
//! glowing on behind them. Three boards, each its own listing:
//!   stacked    chips standing up as blocks on a board, seen at an angle
//!   processor  one big chip from above, copper fanning out on every side
//!   dark       a whole board you only see where a signal has just passed
//! Everything is measured in rows (u). Each cell's trace, and how far along it
//! lies, is worked out once per size; a frame only moves the signals.

use super::night::{Flags, Grid};
use super::techy::{self, Phosphor, Rgb, rgb64};
use super::{Device, Look, Opts, Out, Painter, Target};
use crate::cpu::Frame;
use crate::gpu::{FontSize, Gpu};
use crate::noise::Seeded;
use std::collections::HashMap;

type P2 = [f64; 2];

/// JavaScript's Math.round (halves go up)
fn round(v: f64) -> f64 {
    (v + 0.5).floor()
}

struct Trace {
    pts: Vec<P2>,
    /// a ring at its end, at its start
    via: bool,
    via0: bool,
    /// ax, ay, bx, by, how far along the trace it starts, its length
    segs: Vec<[f64; 6]>,
    len: f64,
    /// a signal is gone where the trace leaves the screen
    reach: f64,
}

#[derive(Clone, Copy, Default)]
struct Solid {
    pts: [P2; 4],
    tone: f64,
    core: bool,
    heart: bool,
    lift: f64,
    block: Option<usize>,
}

struct Board {
    traces: Vec<Trace>,
    solids: Vec<Solid>,
    /// a trace's width, u
    w: f64,
}

fn trace(pts: Vec<P2>, via: bool, via0: bool) -> Trace {
    Trace { pts, via, via0, segs: Vec::new(), len: 0.0, reach: 0.0 }
}

/// The fan-out of a square chip: each pin's trace goes straight, then 45
/// degrees, then straight again. Outer pins turn first, so none cross.
fn fan(cx: f64, cy: f64, half: f64, n: usize, pitch: f64, far: f64, r: &mut Seeded) -> Vec<Trace> {
    let mid = (n - 1) as f64 / 2.0;
    let mut out = Vec::new();
    for side in 0..4 {
        for i in 0..n {
            let p = (i as f64 - mid) * pitch;
            let a = p.abs();
            let sg = if p < 0.0 { -1.0 } else { 1.0 };
            let (d1, dg) = (5.0 + (mid * pitch - a) * 0.414, 5.0 + a * 1.05);
            let via = r.next() < 0.4;
            let l = if via { 8.0 + r.next() * 34.0 } else { far };
            let turn = |[o, s]: P2| -> P2 {
                match side {
                    0 => [cx + o, cy + s],
                    1 => [cx + s, cy + o],
                    2 => [cx - o, cy + s],
                    _ => [cx + s, cy - o],
                }
            };
            let local = [[half, p], [half + d1, p], [half + d1 + dg, p + sg * dg], [half + d1 + dg + l, p + sg * dg]];
            out.push(trace(local.iter().map(|&q| turn(q)).map(|q| [round(q[0]), round(q[1])]).collect(), via, false));
        }
    }
    out
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> [P2; 4] {
    [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

/// The cores of a chip: 4 by 4, the middle four joined into one (the heart)
fn cores(size: f64, pitch: f64, wide: f64, mut each: impl FnMut(f64, f64, f64, bool)) {
    for y in 0..4 {
        for x in 0..4 {
            let heart = x % 3 > 0 && y % 3 > 0;
            if heart && (x == 2 || y == 2) {
                continue;
            }
            each(x as f64 * pitch, y as f64 * pitch, if heart { wide } else { size }, heart);
        }
    }
}

fn processor(w: f64, h: f64) -> Board {
    let mut r = Seeded::new(11);
    let half = 25.0;
    let (cx, cy) = (round(w * if w > h { 0.58 } else { 0.5 }), round(h / 2.0));
    let mut solids = vec![Solid { pts: rect(cx - half, cy - half, 2.0 * half, 2.0 * half), tone: 0.2, ..Default::default() }];
    cores(8.0, 10.0, 18.0, |x, y, s, heart| {
        let tone = if heart { 0.62 } else { 0.34 + 0.16 * r.next() };
        solids.push(Solid { pts: rect(cx - 19.0 + x, cy - 19.0 + y, s, s), tone, core: !heart, heart, lift: 1.0, block: None });
    });
    Board { traces: fan(cx, cy, half, 11, 4.0, 300.0, &mut r), solids, w: 2.0 }
}

fn stacked(w: f64, h: f64) -> Board {
    let mut r = Seeded::new(5);
    // a point of the board, seen at an angle
    let p = |x: f64, y: f64, z: f64| -> P2 { [w * if w > h { 0.6 } else { 0.5 } + (x - y) * 0.88, h * 0.54 + (x + y) * 0.48 - z] };
    let mut solids: Vec<Solid> = Vec::new();
    let mut n = 0;
    // a box's three faces that show
    let mut cube = |x: f64, y: f64, s: f64, z0: f64, z1: f64, tone: f64, core: bool, heart: bool| {
        let (x1, y1, block) = (x + s, y + s, Some(n));
        n += 1;
        solids.push(Solid { pts: [p(x, y1, z0), p(x1, y1, z0), p(x1, y1, z1), p(x, y1, z1)], tone: tone * 0.55, core, heart, lift: 0.5, block });
        solids.push(Solid { pts: [p(x1, y, z0), p(x1, y1, z0), p(x1, y1, z1), p(x1, y, z1)], tone: tone * 0.3, core, heart, lift: 0.5, block });
        solids.push(Solid { pts: [p(x, y, z1), p(x1, y, z1), p(x1, y1, z1), p(x, y1, z1)], tone, core, heart, lift: 1.0, block });
    };
    cube(-27.0, -27.0, 54.0, 0.0, 7.0, 0.3, false, false);
    let mut blocks: Vec<(f64, f64, f64, f64, bool)> = Vec::new();
    cores(9.5, 11.5, 21.0, |x, y, s, heart| {
        let up = if heart {
            16.0
        } else if x + y < 24.0 && (x == 0.0 || y == 0.0) {
            3.0
        } else {
            4.0 + round(r.next() * 4.0)
        };
        blocks.push((x - 22.0, y - 22.0, s, up, heart));
    });
    blocks.sort_by(|a, b| (a.0 + a.1 + a.2).total_cmp(&(b.0 + b.1 + b.2))); // far to near
    for (x, y, s, up, heart) in blocks {
        cube(x, y, s, 7.0, 7.0 + up, if heart { 0.85 } else { 0.6 }, !heart, heart);
    }
    let mut traces = fan(0.0, 0.0, 27.0, 11, 4.6, 260.0, &mut r);
    for t in &mut traces {
        t.pts = t.pts.iter().map(|q| p(q[0], q[1], 0.0)).collect();
    }
    Board { traces, solids, w: 2.1 }
}

/// Traces grown at random on a coarse grid until the board is full
fn dark(w: f64, h: f64) -> Board {
    let mut r = Seeded::new(77);
    let s = 4.0;
    let (gw, gh) = ((w / s).ceil() as i32 + 2, (h / s).ceil() as i32 + 2);
    let mut occ = vec![false; (gw * gh) as usize];
    const D: [[i32; 2]; 8] = [[1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0], [-1, -1], [0, -1], [1, -1]];
    let (mut solids, mut traces) = (Vec::new(), Vec::new());
    for (fx, fy, cw, ch) in [(0.36, 0.2, 9, 6), (0.66, 0.5, 12, 10), (0.42, 0.68, 6, 8), (0.85, 0.2, 7, 5)] {
        let (x0, y0) = (round(fx * gw as f64) as i32, round(fy * gh as f64) as i32);
        for y in y0..gh.min(y0 + ch) {
            for x in x0..gw.min(x0 + cw) {
                occ[(y * gw + x) as usize] = true;
            }
        }
        solids.push(Solid { pts: rect(x0 as f64 * s - 1.0, y0 as f64 * s - 1.0, cw as f64 * s - 2.0, ch as f64 * s - 2.0), tone: 0.07, ..Default::default() });
    }
    for _ in 0..5000 {
        let (mut x, mut y) = ((r.next() * gw as f64).floor() as i32, (r.next() * gh as f64).floor() as i32);
        let mut d = (r.next() * 4.0).floor() as usize * 2;
        let mut run = 0;
        let free = |occ: &[bool], x: i32, y: i32| x >= 0 && y >= 0 && x < gw && y < gh && !occ[(y * gw + x) as usize];
        if !free(&occ, x, y) {
            continue;
        }
        // may it step in direction e from (x, y)? never across another diagonal
        let go = |occ: &[bool], x: i32, y: i32, e: usize| {
            let [dx, dy] = D[e];
            free(occ, x + dx, y + dy) && !(dx != 0 && dy != 0 && occ[(y * gw + x + dx) as usize] && occ[((y + dy) * gw + x) as usize])
        };
        let mut pts = vec![[x, y]];
        occ[(y * gw + x) as usize] = true;
        for _ in 0..60 {
            let mut e = Some(d);
            if (run > 3 && r.next() < 0.16) || !go(&occ, x, y, d) {
                let side = if r.next() < 0.5 { 1 } else { 7 };
                e = [(d + side) % 8, (d + 8 - side) % 8].into_iter().find(|&e| go(&occ, x, y, e)).or(if go(&occ, x, y, d) { Some(d) } else { None });
                run = 0;
            }
            let Some(e) = e else { break };
            d = e;
            run += 1;
            x += D[d][0];
            y += D[d][1];
            occ[(y * gw + x) as usize] = true;
            pts.push([x, y]);
        }
        if pts.len() > 5 {
            traces.push(trace(pts.iter().map(|q| [q[0] as f64 * s, q[1] as f64 * s]).collect(), true, true));
        }
    }
    Board { traces, solids, w: 1.6 }
}

fn point_on(t: &Trace, s: f64) -> P2 {
    let e = t.segs.iter().find(|g| s <= g[4] + g[5]).unwrap_or(t.segs.last().unwrap());
    let u = ((s - e[4]) / e[5]).clamp(0.0, 1.0);
    [e[0] + (e[2] - e[0]) * u, e[1] + (e[3] - e[1]) * u]
}

struct Signal {
    k: usize,
    t0: f64,
    back: bool,
    colour: Option<Rgb>,
    power: f64,
    reach: f64,
    head: f64,
}

/// The numbers that differ between the boards: speed in u a second, seconds
/// between signals, how long copper glows on, how many signals, copper at rest
struct Pace {
    speed: f64,
    every: f64,
    tau: f64,
    max: usize,
    base: f64,
}

struct Silicon {
    grid: Grid,
    ph: Phosphor,
    is_dark: bool,
    lines: bool,
    pace: Pace,
    board: Board,
    /// rows per u, a column in u, the share of the screen kept dark on the left
    s: f64,
    ux: f64,
    left: f64,
    // the cells that hold something: where, its trace (or -1) and how far along, its solid (or -1), how much of it is covered
    live: Vec<usize>,
    own: Vec<i32>,
    sol: Vec<i32>,
    at: Vec<f32>,
    cov: Vec<f32>,
    usable: Vec<usize>,
    clear: Vec<usize>,
    cores: Vec<Vec<usize>>,
    halo: Vec<f32>,
    // per cell of the screen: its trace, its solid, or -1
    on_trace: Vec<i32>,
    on_solid: Vec<i32>,
    rand: Seeded,
    signals: Vec<Signal>,
    /// when the next one sets off
    next: f64,
    /// messages already sent off: when each arrived, its trace, how long its run in takes
    sent: Vec<(u64, usize, f64)>,
}

pub fn stacked_chips(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    make(Some(gpu), to, opts, opts.get("board").map_or("stacked", String::as_str))
}
pub fn processor_chip(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    make(Some(gpu), to, opts, "processor")
}
pub fn in_the_dark(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    make(Some(gpu), to, opts, "dark")
}
// the same three drawn on the CPU
pub fn stacked_chips_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(make(None, to, opts, opts.get("board").map_or("stacked", String::as_str)))
}
pub fn processor_chip_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(make(None, to, opts, "processor"))
}
pub fn in_the_dark_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(make(None, to, opts, "dark"))
}

fn make(gpu: Device, to: Target, opts: &Opts, name: &str) -> Box<dyn Painter> {
    // H / 128 rows on the screen's short side, or finer by a whole number: whole rows stay whole
    let short = (to.px_w.min(to.px_h) as f32 / to.dpr) as f64;
    let fine = (short / 640.0).floor().max(1.0);
    let px = (short / 128.0 / fine / 1.02).max(3.0) as f32;
    let lines = techy::crt(opts);
    let grid = Grid::new(gpu, to, "silicon", FontSize { rows: 1.0, min: px, max: px, line: 1.02 }, "#+01", Flags { crt: lines, fill: !lines, ..Default::default() });
    let d = grid.dims();
    let (cols, rows) = (grid.cols, grid.rows);
    let s = fine;
    let (uw, uh) = ((d.w / d.ch) as f64 / s, rows as f64 / s); // the screen in u
    let ux = (d.cw / d.ch) as f64 / s; // a column, in u
    let uy = 1.0 / s;
    let (mut board, pace) = match name {
        "processor" => (processor(uw, uh), Pace { speed: 46.0, every: 0.5, tau: 1.4, max: 9, base: 0.17 }),
        "dark" => (dark(uw, uh), Pace { speed: 34.0, every: 0.16, tau: 1.9, max: 26, base: 0.035 }),
        _ => (stacked(uw, uh), Pace { speed: 46.0, every: 0.55, tau: 1.4, max: 9, base: 0.14 }),
    };
    let n = cols * rows;
    let (mut own, mut sol, mut at, mut cov) = (vec![-1i32; n], vec![-1i32; n], vec![0f32; n], vec![0f32; n]);
    // the cells of a box in u: fn(cell, its middle in u)
    let each = |x0: f64, y0: f64, x1: f64, y1: f64, f: &mut dyn FnMut(usize, f64, f64)| {
        let mut y = (y0 * s).floor().max(0.0);
        while y < (rows as f64).min(y1 * s) {
            let mut x = (x0 / ux).floor().max(0.0);
            while x < (cols as f64).min(x1 / ux) {
                f(y as usize * cols + x as usize, (x + 0.5) * ux, (y + 0.5) * uy);
                x += 1.0;
            }
            y += 1.0;
        }
    };
    let part = |v: f64| (v * s + 0.5).clamp(0.0, 1.0); // how much of a cell lies inside an edge v away
    let w = board.w;
    for (k, t) in board.traces.iter_mut().enumerate() {
        for i in 1..t.pts.len() {
            let ([ax, ay], [bx, by]) = (t.pts[i - 1], t.pts[i]);
            let l = (bx - ax).hypot(by - ay);
            if l == 0.0 {
                continue;
            }
            let len = t.len;
            t.segs.push([ax, ay, bx, by, len, l]);
            each(ax.min(bx) - w, ay.min(by) - w, ax.max(bx) + w, ay.max(by) + w, &mut |i, x, y| {
                let u = (((x - ax) * (bx - ax) + (y - ay) * (by - ay)) / (l * l)).clamp(0.0, 1.0);
                let a = part(w / 2.0 - (x - ax - u * (bx - ax)).hypot(y - ay - u * (by - ay)));
                if a <= 0.05 || a <= cov[i] as f64 {
                    return;
                }
                cov[i] = a as f32;
                own[i] = k as i32;
                at[i] = (len + u * l) as f32;
            });
            t.len += l;
        }
        // vias: rings
        let ring = w * 1.25;
        let mut ends = Vec::new();
        if t.via {
            ends.push((*t.pts.last().unwrap(), t.len));
        }
        if t.via0 {
            ends.push((t.pts[0], 0.0));
        }
        for ([vx, vy], along) in ends {
            each(vx - ring - 1.0, vy - ring - 1.0, vx + ring + 1.0, vy + ring + 1.0, &mut |i, x, y| {
                let dist = (x - vx).hypot(y - vy);
                let a = part(ring - dist);
                if a <= 0.05 {
                    return;
                }
                cov[i] = (a - part(w * 0.5 - dist)).max(0.0) as f32;
                own[i] = k as i32;
                at[i] = along as f32;
            });
        }
        let mut reach = 0.0;
        while reach < t.len {
            let p = point_on(t, reach);
            if p[0] < -4.0 || p[1] < -4.0 || p[0] > uw + 4.0 || p[1] > uh + 4.0 {
                break;
            }
            reach += 1.0;
        }
        t.reach = t.len.min(reach.max(6.0));
    }
    for (k, p) in board.solids.iter().enumerate() {
        let xs = p.pts.map(|q| q[0]);
        let ys = p.pts.map(|q| q[1]);
        let mid = [(xs[0] + xs[2]) / 2.0, (ys[0] + ys[2]) / 2.0];
        // how far inside each edge a point is
        let near = |x: f64, y: f64| {
            (0..4)
                .map(|n| {
                    let ([ax, ay], [bx, by]) = (p.pts[n], p.pts[(n + 1) % 4]);
                    let l = (bx - ax).hypot(by - ay);
                    let side = ((bx - ax) * (mid[1] - ay) - (by - ay) * (mid[0] - ax)).signum();
                    side * ((bx - ax) * (y - ay) - (by - ay) * (x - ax)) / l
                })
                .fold(f64::MAX, f64::min)
        };
        let lo = |v: [f64; 4]| v.iter().copied().fold(f64::MAX, f64::min);
        let hi = |v: [f64; 4]| v.iter().copied().fold(f64::MIN, f64::max);
        each(lo(xs), lo(ys), hi(xs), hi(ys), &mut |i, x, y| {
            let near = near(x, y);
            if near < 0.0 {
                return;
            }
            sol[i] = k as i32;
            own[i] = -1;
            cov[i] = (near / 0.9).min(1.0) as f32; // a dark groove round each piece
        });
    }
    let live: Vec<usize> = (0..n).filter(|&i| cov[i] > 0.04).collect();
    let take_i = |from: &[i32]| -> Vec<i32> { live.iter().map(|&i| from[i]).collect() };
    let take_f = |from: &[f32]| -> Vec<f32> { live.iter().map(|&i| from[i]).collect() };
    let (l_own, l_sol) = (take_i(&own), take_i(&sol));
    // the traces with cells on the screen, in the order they are met
    let mut usable: Vec<usize> = Vec::new();
    let mut met = vec![false; board.traces.len()];
    for &k in &l_own {
        if k >= 0 && !met[k as usize] {
            met[k as usize] = true;
            if board.traces[k as usize].reach > 12.0 {
                usable.push(k as usize);
            }
        }
    }
    // the pieces a waiting app can take: cores, each the solids of one block
    let mut by_core: Vec<(Option<usize>, Vec<usize>)> = Vec::new();
    for (k, p) in board.solids.iter().enumerate() {
        if !p.core {
            continue;
        }
        match by_core.iter_mut().find(|c| p.block.is_some() && c.0 == p.block) {
            Some(c) => c.1.push(k),
            None => by_core.push((p.block, vec![k])),
        }
    }
    let left = if uw > uh { 0.06 } else { -0.3 }; // portrait: no dark strip on the left
    // waiting apps only take what you can see: cores not hidden behind the big
    // one, traces clear of the dark strip on the left
    let (mut seen_s, mut seen_t): (HashMap<i32, usize>, HashMap<i32, usize>) = (HashMap::new(), HashMap::new());
    for (j, &i) in live.iter().enumerate() {
        if l_sol[j] >= 0 {
            *seen_s.entry(l_sol[j]).or_default() += 1;
        } else if (i % cols) as f64 / cols as f64 > left + 0.14 {
            *seen_t.entry(l_own[j]).or_default() += 1;
        }
    }
    let area = |ks: &[usize]| -> usize { ks.iter().map(|&k| seen_s.get(&(k as i32)).copied().unwrap_or(0)).sum() };
    let most = by_core.iter().map(|c| area(&c.1)).max().unwrap_or(0);
    let cores: Vec<Vec<usize>> = by_core.iter().filter(|c| area(&c.1) as f64 > most as f64 * 0.45).map(|c| c.1.clone()).collect();
    let enough = (w * s * w / ux) * 8.0; // cells in a stretch of trace 8 widths long
    let mut clear: Vec<usize> = usable.iter().copied().filter(|&k| seen_t.get(&(k as i32)).copied().unwrap_or(0) as f64 > enough).collect();
    if clear.is_empty() {
        clear = usable.clone();
    }
    Box::new(Silicon {
        grid,
        ph: techy::phosphor(opts),
        is_dark: name == "dark",
        lines,
        pace,
        board,
        s,
        ux,
        left,
        at: take_f(&at),
        cov: take_f(&cov),
        own: l_own,
        sol: l_sol,
        live,
        usable,
        clear,
        cores,
        halo: vec![0.0; n],
        on_trace: own,
        on_solid: sol,
        rand: Seeded::new(20261126),
        signals: Vec::new(),
        next: -1.0,
        sent: Vec::new(),
    })
}

impl Silicon {
    fn pick(&mut self) -> usize {
        self.usable[(self.rand.next() * self.usable.len() as f64).floor() as usize]
    }

    fn send(&mut self, k: usize, t0: f64, back: bool, colour: Option<Rgb>, power: f64) {
        self.signals.push(Signal { k, t0, back, colour, power, reach: self.board.traces[k].reach, head: 0.0 });
    }

    fn traffic(&mut self, t: f64, look: &Look) {
        if self.usable.is_empty() {
            return;
        }
        if self.next < 0.0 {
            // already under way when the wallpaper starts
            self.next = t;
            for _ in 0..self.pace.max {
                let k = self.pick();
                let t0 = t - self.rand.next() * 3.0;
                let back = self.rand.next() < 0.4;
                self.send(k, t0, back, None, 1.0);
            }
        }
        let (speed, tau) = (self.pace.speed, self.pace.tau);
        self.signals.retain(|s| t - s.t0 < s.reach / speed + tau * 5.0);
        if t > self.next {
            self.next = t + self.pace.every * (0.5 + self.rand.next());
            if self.signals.len() < self.pace.max * 2 {
                let k = self.pick();
                let back = self.rand.next() < 0.4;
                self.send(k, t, back, None, 1.0);
            }
        }
        for m in &look.apps.messages {
            if self.sent.iter().any(|s| s.0 == m.t0.to_bits()) {
                continue;
            }
            // a message: a signal in its colour running in along one trace, then out along others
            let k = self.pick();
            let run = self.board.traces[k].reach / speed;
            self.sent.push((m.t0.to_bits(), k, run));
            if self.sent.len() > 40 {
                self.sent.remove(0);
            }
            let colour = Some(rgb64(m.colour));
            self.send(k, t, true, colour, 1.5);
            for n in 0..4 {
                let k = self.pick();
                self.send(k, t + run + 0.1 * n as f64, false, colour, 1.2);
            }
        }
        for s in &mut self.signals {
            s.head = (t - s.t0) * speed;
        }
    }

    /// The core of a waiting app in place i: the solids of one block
    fn core_of(&self, i: usize) -> &[usize] {
        let n = self.cores.len();
        &self.cores[(i * if n % 5 != 0 { 5 } else { 3 } + 1) % n]
    }
    /// ...or, on a board without cores, its trace
    fn trace_of(&self, i: usize) -> usize {
        self.clear[(((i as f64 * 0.618 + 0.3) % 1.0) * self.clear.len() as f64).floor() as usize]
    }
}

impl Painter for Silicon {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        self.frame(&mut Out::Gpu(gpu, target), look)
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        self.frame(&mut Out::Cpu(frame), look)
    }
}

impl Silicon {
    /// Work out this frame and draw it to `out`. Returns the waiting app under the cursor.
    fn frame(&mut self, out: &mut Out, look: &Look) -> Option<String> {
        let (t, now, apps) = (look.t, look.now, look.apps);
        self.traffic(t, look);
        let (cols, rows) = (self.grid.cols, self.grid.rows);
        let (s_rows, ux, reach_r) = (self.s, self.ux, 7.0);
        let Pace { speed, tau, base, .. } = self.pace;
        // by trace, so a cell looks only at its own
        let mut by: Vec<Vec<usize>> = vec![Vec::new(); self.board.traces.len()];
        self.halo.fill(0.0);
        for (n, s) in self.signals.iter().enumerate() {
            by[s.k].push(n);
            if s.head < 0.0 || s.head > s.reach {
                continue;
            }
            let [x, y] = point_on(&self.board.traces[s.k], if s.back { s.reach - s.head } else { s.head });
            let mut r = ((y - reach_r) * s_rows).floor().max(0.0);
            while r < (rows as f64).min((y + reach_r) * s_rows) {
                let mut c = ((x - reach_r) / ux).floor().max(0.0);
                while c < (cols as f64).min((x + reach_r) / ux) {
                    self.halo[r as usize * cols + c as usize] += (0.35 * s.power * (-(((c + 0.5) * ux - x).powi(2) + ((r + 0.5) / s_rows - y).powi(2)) / 9.0).exp()) as f32;
                    c += 1.0;
                }
                r += 1.0;
            }
        }
        // the pieces waiting apps have lit: colour and how far
        let (mut lit_solid, mut lit_trace): (HashMap<usize, (Rgb, f64)>, HashMap<usize, (Rgb, f64)>) = (HashMap::new(), HashMap::new());
        for a in &apps.waiting {
            let v = (rgb64(a.colour), apps.lit(a, now) as f64);
            if !self.cores.is_empty() {
                for &k in self.core_of(a.i) {
                    lit_solid.insert(k, v);
                }
            } else if !self.usable.is_empty() {
                lit_trace.insert(self.trace_of(a.i), v);
            }
        }
        // signals leaving or reaching the chip warm its heart; a message tints it
        let mut warm = 0.0;
        for s in &self.signals {
            let dt = if s.back { t - s.t0 - s.reach / speed } else { t - s.t0 };
            if dt > 0.0 {
                warm += 0.12 * (-dt / 0.8).exp();
            }
        }
        let (mut tint, mut tinted) = ([0.0; 3], 0.0);
        for m in &apps.messages {
            let run = self.sent.iter().find(|s| s.0 == m.t0.to_bits()).map_or(0.0, |s| s.2);
            let dt = now - m.t0 - run;
            let k = if dt > 0.0 { (dt / 0.2).min(1.0) * (-dt / (m.tau * 0.5)).exp() } else { 0.0 };
            if k > tinted {
                (tint, tinted) = (rgb64(m.colour), k);
            }
        }
        let (flash, ink) = (apps.flash(now) as f64, self.ph.ink);
        let (lines, is_dark, left) = (self.lines, self.is_dark, self.left);
        let grid = &mut self.grid;
        grid.clear();
        for n in 0..self.live.len() {
            let i = self.live[n];
            let (r, c) = (i / cols, i % cols);
            let (cv, halo) = (self.cov[n] as f64, self.halo[i] as f64);
            let (mut k, mut hot, mut col, mut mix, mut slot): (f64, f64, Option<Rgb>, f64, u8) = (0.0, 0.0, None, 0.0, 1);
            if self.sol[n] >= 0 {
                let id = self.sol[n] as usize;
                let p = &self.board.solids[id];
                k = p.tone * (1.0 + 0.1 * (id as f64 * 5.0 + t * 0.6).sin() + 0.5 * flash) + if p.heart { warm * p.lift } else { 0.0 } + halo * 0.3;
                if p.tone < 0.25 {
                    // the chip's package: a lighter character, or a dimmer solid
                    slot = if lines { 2 } else { 1 };
                    k *= if lines { 1.3 } else { 0.7 };
                }
                if let Some(&(c, a)) = lit_solid.get(&id) {
                    k += (0.9 * p.lift - k) * a;
                    (col, mix) = (Some(c), a);
                }
                if p.heart && tinted > 0.02 {
                    (col, mix) = (Some(tint), tinted);
                    k += 0.5 * tinted * p.lift;
                }
                k *= cv;
            } else {
                // the left of the screen stays dark, for the icons
                let edge = (((c as f64 + 0.5) / cols as f64 - left) / 0.2).clamp(0.0, 1.0);
                let (mut glow, own, at) = (0.0, self.own[n] as usize, self.at[n] as f64);
                if is_dark {
                    slot = if (c * 7 + r * 13 + own) % 5 < 2 { 3 } else { 4 };
                }
                for &j in &by[own] {
                    let s = &self.signals[j];
                    let d = s.head - if s.back { s.reach - at } else { at };
                    if d < 0.0 || (s.back && at > s.reach) {
                        continue;
                    }
                    let e = d / speed;
                    let g = (0.4 * (-e / 0.12).exp() + 0.75 * (-e / tau).exp()) * s.power;
                    if g > glow {
                        glow = g;
                        (col, mix) = (s.colour, 1.0);
                    }
                    if d < 10.0 {
                        hot = hot.max((-d / 1.6).exp());
                    }
                }
                if let Some(&(c, a)) = lit_trace.get(&own) {
                    glow = glow.max(0.65 * a);
                    (col, mix) = (Some(c), a);
                }
                k = (base * edge * (1.0 + 2.0 * flash) + glow * edge.max(0.12) + halo * edge * if is_dark { 0.9 } else { 0.5 } + if is_dark { 0.25 * flash * edge } else { 0.0 }) * cv;
            }
            k *= if lines { 1.25 } else { 0.9 }; // what the scanlines take
            if k < 0.03 {
                continue;
            }
            let w = (0.8 * hot + 0.25 * (k - 0.9).max(0.0)).min(0.85);
            let m = k.min(1.0);
            let mut rgb = ink;
            if let Some(col) = col {
                for q in 0..3 {
                    rgb[q] += (col[q] - rgb[q]) * mix;
                }
            }
            grid.put_slot(i, slot, (rgb[0] + (1.0 - rgb[0]) * w) * m, (rgb[1] + (1.0 - rgb[1]) * w) * m, (rgb[2] + (1.0 - rgb[2]) * w) * m);
        }
        let d = grid.dims();
        grid.draw_to(out, t as f32);

        // The waiting app whose core or trace is under the cursor: the nearest one
        // within a couple of u, so a thin trace is easy to rest on
        let (px, py) = look.cursor?;
        let (cc, cq, reach) = ((px / d.cw).floor() as f64, (py / d.ch).floor() as f64, 2.2);
        let (mut best, mut found) = (reach, None);
        let mut r = (cq - reach * s_rows).floor().max(0.0);
        while r <= (rows as f64 - 1.0).min(cq + reach * s_rows) {
            let mut c = (cc - reach / ux).floor().max(0.0);
            while c <= (cols as f64 - 1.0).min(cc + reach / ux) {
                let (i, dist) = (r as usize * cols + c as usize, ((c - cc) * ux).hypot((r - cq) / s_rows));
                if dist < best {
                    let app = apps.waiting.iter().find(|a| {
                        if !self.cores.is_empty() {
                            self.on_solid[i] >= 0 && self.core_of(a.i).contains(&(self.on_solid[i] as usize))
                        } else {
                            !self.usable.is_empty() && self.trace_of(a.i) as i32 == self.on_trace[i]
                        }
                    });
                    if let Some(app) = app {
                        (best, found) = (dist, Some(app.source.clone()));
                    }
                }
                c += 1.0;
            }
            r += 1.0;
        }
        found
    }
}
