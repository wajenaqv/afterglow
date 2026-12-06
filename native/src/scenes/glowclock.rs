//! The glowing styles of the clock wallpaper (src/wallpapers/glowclock.js):
//!   tube     the time as a glowing tube written by a CRT's beam: a white-hot
//!            core, and behind the beam's slow round the phosphor cooling. On a
//!            new minute the old digits cool away while the beam writes the new
//!   jelly    glassy digits with a bright rim and a soft glow, breathing
//!   eclipse  dark digits with the light behind them, spilling round the edges
//!
//! A message runs through the digits in the app's colour and fades over the
//! afterglow; a flash brightens everything; waiting apps are the dots under
//! the date. What a cell holds is worked out once per time: for a tube its
//! distance to the stroke and how far along the beam's path it is, for the
//! others its light. Each frame only moves the beam, the breathing and the
//! message.

use super::clock::{DateLine, Dots, Rgb, col, mix};
use super::clocktime::{self, Moment};
use super::night::{Flags, Grid};
use super::points::GLYPHS;
use super::sysfont;
use super::{Device, Look, Opts, Out, Painter, Target};
use crate::apps::Fresh;
use crate::cpu::Frame;
use crate::gpu::{FontSize, Gpu};
use crate::noise::{hash, sstep};

/// how much of its cell each of GLYPHS covers (points-cpu.js)
const INK: [f64; 11] = [0.052, 0.092, 0.124, 0.184, 0.213, 0.234, 0.284, 0.325, 0.349, 0.363, 0.461];
const GAIN: f64 = 1.35;
const DITHER: f64 = 0.5; // between neighbouring characters in a wide glow, so its steps don't draw contours
const BEAM: f64 = 6.0; // seconds for the beam to go round
const WHITE: Rgb = [1.0, 1.0, 1.0];
const JELLY: [Rgb; 2] = [[0.62, 0.95, 1.0], [0.72, 0.42, 1.0]];

struct Phosphor {
    hot: Rgb,
    glow: Rgb,
    cool: Rgb,
}
fn phosphor(tint: &str) -> Phosphor {
    let (hot, glow, cool) = match tint {
        "green" => ([0.88, 1.0, 0.95], [0.2, 1.0, 0.6], [0.05, 0.5, 0.35]),
        "warm" => ([1.0, 0.95, 0.8], [1.0, 0.66, 0.16], [0.75, 0.22, 0.05]),
        "cool" => ([0.92, 0.97, 1.0], [0.34, 0.66, 1.0], [0.25, 0.2, 0.85]),
        "grey" => ([1.0, 1.0, 1.0], [0.78, 0.84, 0.95], [0.3, 0.32, 0.42]),
        _ => ([0.86, 0.94, 1.0], [0.5, 1.0, 0.42], [0.85, 0.62, 0.1]),
    };
    Phosphor { hot, glow, cool }
}

/// The tube's digits, in a box 1 wide and 1.4 tall: strokes, corners rounded off later
fn digit(c: char) -> &'static [&'static [(f64, f64)]] {
    match c {
        '0' => &[&[(0.22, 0.0), (0.78, 0.0), (1.0, 0.22), (1.0, 1.18), (0.78, 1.4), (0.22, 1.4), (0.0, 1.18), (0.0, 0.22), (0.22, 0.0)]],
        '1' => &[&[(0.22, 0.3), (0.58, 0.0), (0.58, 1.4)], &[(0.25, 1.4), (0.92, 1.4)]],
        '2' => &[&[(0.0, 0.3), (0.2, 0.0), (0.8, 0.0), (1.0, 0.24), (1.0, 0.5), (0.04, 1.4)], &[(0.04, 1.4), (1.0, 1.4)]],
        '3' => &[&[(0.02, 0.2), (0.24, 0.0), (0.76, 0.0), (0.97, 0.2), (0.97, 0.45), (0.74, 0.64), (0.4, 0.64)], &[(0.74, 0.64), (1.0, 0.86), (1.0, 1.18), (0.78, 1.4), (0.22, 1.4), (0.0, 1.18)]],
        '4' => &[&[(0.74, 1.4), (0.74, 0.0)], &[(0.74, 0.0), (0.0, 1.0)], &[(0.0, 1.0), (1.0, 1.0)]],
        '5' => &[&[(0.95, 0.0), (0.1, 0.0)], &[(0.1, 0.0), (0.04, 0.6)], &[(0.04, 0.6), (0.3, 0.52), (0.76, 0.54), (1.0, 0.78), (1.0, 1.14), (0.78, 1.4), (0.22, 1.4), (0.0, 1.2)]],
        '6' => &[&[(0.86, 0.05), (0.45, 0.08), (0.06, 0.5), (0.0, 1.0), (0.04, 1.2), (0.24, 1.4), (0.78, 1.4), (1.0, 1.16), (1.0, 0.86), (0.78, 0.62), (0.24, 0.62), (0.02, 0.86)]],
        '7' => &[&[(0.0, 0.0), (1.0, 0.0)], &[(1.0, 0.0), (0.36, 1.4)]],
        '8' => &[&[(0.5, 0.64), (0.2, 0.62), (0.05, 0.45), (0.05, 0.2), (0.24, 0.0), (0.76, 0.0), (0.95, 0.2), (0.95, 0.45), (0.8, 0.62), (0.5, 0.64)], &[(0.5, 0.64), (0.78, 0.66), (1.0, 0.88), (1.0, 1.16), (0.78, 1.4), (0.22, 1.4), (0.0, 1.16), (0.0, 0.88), (0.22, 0.66), (0.5, 0.64)]],
        '9' => &[&[(0.98, 0.54), (0.78, 0.78), (0.22, 0.78), (0.0, 0.54), (0.0, 0.24), (0.22, 0.0), (0.76, 0.0), (0.96, 0.2), (1.0, 0.4), (0.94, 0.9), (0.55, 1.32), (0.14, 1.36)]],
        ':' => &[&[(0.16, 0.42), (0.16, 0.5)], &[(0.16, 0.92), (0.16, 1.0)]],
        _ => &[],
    }
}
/// A line with its corners cut off, twice
fn rounded(line: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut p = line.to_vec();
    for _ in 0..2 {
        if p.len() <= 2 {
            break;
        }
        let between = |a: (f64, f64), b: (f64, f64), t: f64| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        let mut o = vec![p[0]];
        for i in 0..p.len() - 1 {
            if i > 0 {
                o.push(between(p[i], p[i + 1], 0.25));
            }
            if i < p.len() - 2 {
                o.push(between(p[i], p[i + 1], 0.75));
            }
        }
        o.push(p[p.len() - 1]);
        p = o;
    }
    p
}

/// The lit cells of one time. Per cell, a tube keeps: how far along the beam's
/// path, body, core, wall; the others: still light, moving light, how far down
/// the digits, how hot, dither.
#[derive(Default)]
struct Lit {
    at: Vec<usize>,
    v: Vec<[f64; 5]>,
}
/// A minute turning over: the time before, each new cell's place in it, and the cells only it had
struct Old {
    from: Lit,
    was: Vec<Option<usize>>,
    only: Vec<usize>,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Tube,
    Jelly,
    Eclipse,
}

struct GlowClock {
    kind: Kind,
    grid: Grid,
    date: DateLine,
    p: Phosphor,
    grad: [Rgb; 2],
    /// the date's colour, 0..255
    low: Rgb,
    twelve: bool,
    size: f64,
    still: bool,
    shown: String,
    cur: Lit,
    old: Option<Old>,
    turned_at: f64,
    /// the bottom of the digits, as a share of the height
    bottom: f64,
    fresh: Fresh,
    /// a message: colour, when, tau
    message: Option<(Rgb, f64, f64)>,
    dots: Dots,
}

/// `gpu`: None draws on the CPU
pub fn glow_clock(gpu: Device, to: Target, opts: &Opts, style: &str) -> Box<dyn Painter> {
    let kind = match style {
        "tube" => Kind::Tube,
        "eclipse" => Kind::Eclipse,
        _ => Kind::Jelly,
    };
    let tint = opts.get("tint").map_or("natural", String::as_str);
    let solid = opts.get("fill").is_some_and(|f| f == "solid");
    let pal = clocktime::palette(opts).map(|c| c.map(|v| v / 255.0));
    // the natural palette is each style's own; the others the clock's
    let colours = if tint == "natural" {
        None
    } else if solid {
        Some([pal[1], pal[1]])
    } else {
        Some(pal)
    };
    let p = match (tint, colours) {
        ("custom", Some(c)) => Phosphor { hot: mix(c[1], WHITE, 0.8), glow: c[1], cool: c[1].map(|v| v * 0.45) },
        _ => phosphor(tint),
    };
    let grad0 = colours.unwrap_or(JELLY);
    let grad = if solid { [mix(grad0[0], grad0[1], 0.85); 2] } else { grad0 };
    let low = if kind == Kind::Tube && tint != "custom" {
        match tint {
            "green" => [51.0, 255.0, 153.0],
            "warm" => [255.0, 168.0, 41.0],
            "cool" => [87.0, 168.0, 255.0],
            "grey" => [199.0, 214.0, 242.0],
            _ => [128.0, 255.0, 107.0],
        }
    } else {
        clocktime::palette(opts)[1]
    };
    // small characters: 128 rows on the shorter side, 4 to 8 px
    let (w, h) = (to.px_w as f32 / to.dpr, to.px_h as f32 / to.dpr);
    let px = (h.min(w) / 128.0).clamp(4.0, 8.0);
    let glyphs = format!("{GLYPHS}ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789");
    let grid = Grid::new(gpu, to, "glowclock", FontSize { rows: 1.0, min: px, max: px, line: 1.02 }, &glyphs, Flags::default());
    let em = (w.min(h) * 0.022).clamp(13.0, 26.0);
    Box::new(GlowClock {
        kind,
        grid,
        date: DateLine::new(gpu, to, em),
        p,
        grad,
        low,
        twelve: clocktime::twelve(opts),
        size: opts.get("size").and_then(|s| s.parse::<f64>().ok()).unwrap_or(1.0).clamp(0.5, 1.6),
        still: opts.contains_key("still"),
        shown: String::new(),
        cur: Lit::default(),
        old: None,
        turned_at: -1e9,
        bottom: 0.6,
        fresh: Fresh::default(),
        message: None,
        dots: Dots::default(),
    })
}

impl GlowClock {
    /// tube: the cells near the strokes
    fn strokes(&mut self, text: &str) -> Lit {
        let d = self.grid.dims();
        let (w, h, cw, ch) = (d.w as f64, d.h as f64, d.cw as f64, d.ch as f64);
        let (cols, rows) = (self.grid.cols, self.grid.rows);
        let wide_of = |c: char| if c == ':' { 0.32 } else { 1.0 };
        let total: f64 = text.chars().map(wide_of).sum::<f64>() + 0.34 * (text.chars().count() as f64 - 1.0);
        let k = ((if w > h { 0.54 } else { 0.84 }) * w * self.size / total).min(0.34 * h * self.size / 1.4);
        let y0 = h * 0.43 - 0.7 * k;
        let big = (1.4 * k / ch / 44.0).max(0.6); // the stroke's width goes with the digits' size
        let (mut x, mut len) = ((w - total * k) / 2.0, 0.0);
        let mut segs = Vec::new();
        for q in text.chars() {
            for line in digit(q) {
                let p: Vec<(f64, f64)> = rounded(line).iter().map(|&(a, b)| (x + a * k, y0 + b * k)).collect();
                for i in 1..p.len() {
                    let l = (p[i].0 - p[i - 1].0).hypot(p[i].1 - p[i - 1].1);
                    segs.push((p[i - 1], p[i], len, l));
                    len += l;
                }
            }
            x += (wide_of(q) + 0.34) * k;
        }
        // per cell: the nearest stroke's distance and how far along the path it is
        let reach = ch * 5.5 * big;
        let mut best: Vec<Option<(f64, f64)>> = vec![None; cols * rows];
        for &((ax, ay), (bx, by), s, l) in &segs {
            let r0 = ((ay.min(by) - reach) / ch).floor().max(0.0) as usize;
            let c0 = ((ax.min(bx) - reach) / cw).floor().max(0.0) as usize;
            let mut r = r0;
            while r < rows && (r as f64) < (ay.max(by) + reach) / ch {
                let mut c = c0;
                while c < cols && (c as f64) < (ax.max(bx) + reach) / cw {
                    let (px, py) = ((c as f64 + 0.5) * cw - ax, (r as f64 + 0.5) * ch - ay);
                    let u = ((px * (bx - ax) + py * (by - ay)) / if l > 0.0 { l * l } else { 1.0 }).clamp(0.0, 1.0);
                    let dist = (px - u * (bx - ax)).hypot(py - u * (by - ay));
                    let slot = &mut best[r * cols + c];
                    if dist < reach && slot.is_none_or(|o| dist < o.0) {
                        *slot = Some((dist, s + u * l));
                    }
                    c += 1;
                }
                r += 1;
            }
        }
        self.bottom = (y0 + 1.4 * k) / h;
        let mut out = Lit::default();
        for (i, b) in best.iter().enumerate() {
            let Some((d0, s)) = *b else { continue };
            let dist = d0 / ch / big;
            let wall = 1.0 / (1.0 + ((dist - 2.1) * 3.0).exp());
            let core = (-(dist / 0.8).powi(2)).exp();
            let body = 0.62 * wall + 1.3 * core + 0.14 * (-(dist - 1.8).max(0.0) / 1.1).exp();
            out.at.push(i);
            out.v.push([s / len, body, core, wall, 0.0]);
        }
        out
    }

    /// jelly and eclipse: the digits of the system's display face, as light
    fn light_of(&mut self, text: &str) -> Lit {
        let d = self.grid.dims();
        let (w, h, cw, ch) = (d.w as f64, d.h as f64, d.cw as f64, d.ch as f64);
        let (cols, rows, n) = (self.grid.cols, self.grid.rows, self.grid.cols * self.grid.rows);
        let eclipse = self.kind == Kind::Eclipse;
        let weight = if eclipse { 700 } else { 600 };
        let px = ((if w > h { 0.56 } else { 0.86 }) * w * self.size / sysfont::width_at_100(text, weight) as f64).min(h * 0.36 * self.size / 73.0) * 100.0;
        let base = h * 0.43 + px * 0.365;
        // the text drawn at the picture's size, then how much of each cell it covers
        let mask = sysfont::draw(text, weight, px as f32, (w / 2.0) as f32, base as f32, w.ceil() as usize, h.ceil() as usize);
        let mut cov = vec![0.0f64; n];
        for r in 0..rows {
            for q in 0..cols {
                let (x0, x1) = ((q as f64 * cw) as usize, (((q + 1) as f64 * cw).ceil() as usize).min(mask.w));
                let (y0, y1) = ((r as f64 * ch) as usize, (((r + 1) as f64 * ch).ceil() as usize).min(mask.h));
                let mut s = 0.0;
                for y in y0..y1 {
                    for x in x0..x1 {
                        s += mask.cover[y * mask.w + x] as f64;
                    }
                }
                if y1 > y0 && x1 > x0 {
                    cov[r * cols + q] = s / ((y1 - y0) * (x1 - x0)) as f64;
                }
            }
        }
        let big = (px * 0.73 / ch / 46.0).max(0.5); // the glow goes with the digits' size
        let rad = |v: f64| ((v * big).round() as usize).max(1);
        let near = blur(&cov, cols, rows, rad(3.0), rad(2.0), 2);
        let soft = blur(&cov, cols, rows, rad(6.0), rad(3.0), 3);
        let far = blur(&cov, cols, rows, rad(13.0), rad(7.0), 4);
        let top = (base - px * 0.73) / h;
        self.bottom = base / h;
        let mut out = Lit::default();
        for i in 0..n {
            if far[i] < 0.004 {
                continue;
            }
            let y = (i / cols) as f64 * ch / h;
            let down = ((y - top) / (self.bottom - top)).clamp(0.0, 1.0);
            let (v, outside) = (cov[i], 1.0 - cov[i]);
            out.at.push(i);
            out.v.push(if eclipse {
                [
                    outside.powf(1.5) * (3.4 * near[i].powf(1.9) + 0.75 * soft[i].powf(1.2)),
                    outside.powf(1.5) * 0.5 * far[i].powf(1.2),
                    (down * 0.7 + 0.3 * (1.0 - near[i])).clamp(0.0, 1.0),
                    (near[i] - 0.25).clamp(0.0, 1.0) * 0.8,
                    DITHER,
                ]
            } else {
                let rim = v * (1.55 * (1.0 - near[i])).clamp(0.0, 1.0).powf(1.2);
                [2.6 * rim + v * (0.3 + 0.18 * down) * (1.0 - rim), outside * (0.5 * near[i] + 0.3 * soft[i].powf(1.3) + 0.22 * far[i].powf(1.4)), down, rim * 0.35, if v > 0.5 { 0.0 } else { 0.35 }]
            });
        }
        out
    }

    fn make(&mut self, text: &str) -> Lit {
        if self.kind == Kind::Tube { self.strokes(text) } else { self.light_of(text) }
    }

    /// light to a character: picked by how much of its cell it covers, the colour makes up the rest
    fn ink(&mut self, i: usize, c: Rgb, dither: f64) {
        let top = c[0].max(c[1]).max(c[2]);
        let full = 1.0 - (-top * 1.5).exp();
        let tone = 0.44 * full * GAIN;
        let (col, row) = ((i % self.grid.cols) as i32, (i / self.grid.cols) as i32);
        if tone < 0.012 + 0.016 * hash(col, row, 5) {
            return;
        }
        let want = tone * (1.2 + if dither != 0.0 { dither * (hash(col, row, 8) - 0.5) } else { 0.0 });
        let mut n = 0;
        while n < INK.len() - 1 && INK[n] < want {
            n += 1;
        }
        let hot = 0.3 * sstep(0.65, 1.0, full);
        let m = (tone / INK[n]).min(1.0) / top;
        self.grid.put_slot(i, n as u8 + 1, (c[0] + (top - c[0]) * hot) * m, (c[1] + (top - c[1]) * hot) * m, (c[2] + (top - c[2]) * hot) * m);
    }

    fn draw_tube(&mut self, t: f64, born: f64, age: f64, lit: f64) {
        let beam = (t % BEAM) / BEAM;
        let (glow, hot_c, cool) = (self.p.glow, self.p.hot, self.p.cool);
        let (cols, share) = (self.grid.cols, (self.grid.dims().cw / self.grid.dims().w) as f64);
        // what is left of the last minute
        let ghost = if self.old.is_some() { 0.9 * (-born / 3.5).exp() } else { 0.0 };
        let old = self.old.take();
        if let Some(old) = &old {
            if ghost > 0.015 {
                for &n in &old.only {
                    let k = ghost * old.from.v[n][1] * 0.8;
                    self.ink(old.from.at[n], cool.map(|v| v * k), 0.0);
                }
            }
        }
        let cur = std::mem::take(&mut self.cur);
        for (n, &i) in cur.at.iter().enumerate() {
            let [s, body, core, wall, _] = cur.v[n];
            let mut d = beam - s;
            if d < 0.0 {
                d += 1.0;
            }
            let a = d * BEAM;
            let hot = (-a / 0.3).exp();
            let on = if born > 4.0 { 1.0 } else { sstep(0.0, 0.15, born / 2.6 - s) };
            let w = (core * (0.5 + 0.5 * hot) + hot * 0.4 * wall).min(1.0);
            let (mut c, mut k) = (glow, on * (0.62 + 0.5 * (-a / 1.8).exp()) * lit);
            if let Some((colour, _, tau)) = self.message {
                let m = message_at((i % cols) as f64 * share, age, tau);
                c = mix(c, colour, (m * 1.2).min(1.0));
                k *= 1.0 + 0.7 * m;
            }
            k *= body;
            let mut c = mix(c, hot_c, w).map(|v| v * k);
            if ghost > 0.015 {
                if let Some(o) = old.as_ref().and_then(|old| old.was[n]) {
                    let q = ghost * old.as_ref().unwrap().from.v[o][1] * 0.8 * (1.0 - on);
                    c = [c[0] + cool[0] * q, c[1] + cool[1] * q, c[2] + cool[2] * q];
                }
            }
            self.ink(i, c, 0.0);
        }
        self.cur = cur;
        self.old = if born > 4.0 && ghost <= 0.015 { None } else { old };
    }

    fn draw_light(&mut self, t: f64, born: f64, age: f64, lit: f64) {
        let d = self.grid.dims();
        let (cols, cw, ch, w, h) = (self.grid.cols, d.cw as f64, d.ch as f64, d.w as f64, d.h as f64);
        let eclipse = self.kind == Kind::Eclipse;
        let [a, b] = self.grad;
        let old = if born > 3.0 { None } else { self.old.take() };
        let cur = std::mem::take(&mut self.cur);
        // a minute turning over: left to right, cell by cell, with a glint where it turns
        let inn = |i: usize| sstep(0.0, 0.5, born / 2.2 - 0.55 * ((i % cols) as f64 * cw / w) - if eclipse { 0.0 } else { 0.25 * hash((i % cols) as i32, (i / cols) as i32, 9) } + 0.1);
        let mut cells: Vec<(usize, [f64; 5])> = Vec::with_capacity(cur.at.len());
        for (n, &i) in cur.at.iter().enumerate() {
            let mut v = cur.v[n];
            if let Some(old) = &old {
                let k = inn(i);
                let before = old.was[n].map(|o| old.from.v[o]);
                v[0] = v[0] * k + before.map_or(0.0, |o| o[0] * (1.0 - k)) + if eclipse { 0.0 } else { 0.25 * k * (1.0 - k) * cur.v[n][0].min(1.0) };
                v[1] = v[1] * k + before.map_or(0.0, |o| o[1] * (1.0 - k));
            }
            cells.push((i, v));
        }
        if let Some(old) = &old {
            for &n in &old.only {
                let (i, mut v) = (old.from.at[n], old.from.v[n]);
                let k = 1.0 - inn(i);
                v[0] *= k;
                v[1] *= k;
                cells.push((i, v));
            }
        }
        for (i, [still, moving, u, hot, dither]) in cells {
            let (x, y) = ((i % cols) as f64 * cw / w, (i / cols) as f64 * ch / h);
            let mut breathe = 1.0 + 0.12 * (t * 0.8 - x * 5.0).sin();
            if eclipse {
                // uneven light, slowly turning
                let ang = (y - 0.43).atan2((x - 0.5) * 1.8);
                breathe = 0.82 + 0.18 * (ang * 5.0 + t * 0.25).sin() + 0.12 * (ang * 13.0 - t * 0.17).sin();
            }
            let mut l = (still + moving * breathe) * lit;
            if eclipse {
                l *= 1.0 + 0.08 * (t * 0.7).sin();
            }
            if l < 0.012 {
                continue;
            }
            let mut c = mix(a, b, u);
            if let Some((colour, _, tau)) = self.message {
                let m = message_at(x, age, tau);
                c = mix(c, colour, m.min(1.0));
                l *= 1.0 + 0.75 * m;
            }
            self.ink(i, mix(c, WHITE, hot).map(|v| v * l), dither);
        }
        self.cur = cur;
        self.old = old;
    }
}

/// how much of the message is at x (0..1 across the screen)
fn message_at(x: f64, age: f64, tau: f64) -> f64 {
    let head = age * 0.55;
    (-((x - head) / 0.12).powi(2)).exp() * if age < 2.4 { 1.0 } else { 0.0 } + 0.6 * sstep(head + 0.02, head - 0.08, x) * (-age / tau).exp()
}

/// A box blur, rx across and ry down, `passes` times
fn blur(src: &[f64], cols: usize, rows: usize, rx: usize, ry: usize, passes: usize) -> Vec<f64> {
    let (rx, ry, cols_i, rows_i) = (rx as i64, ry as i64, cols as i64, rows as i64);
    let mut a = src.to_vec();
    for _ in 0..passes {
        let (mut b, mut e) = (vec![0.0; a.len()], vec![0.0; a.len()]);
        for r in 0..rows {
            let mut s = 0.0;
            for c in -rx..cols_i {
                if c + rx < cols_i {
                    s += a[r * cols + (c + rx) as usize];
                }
                if c - rx - 1 >= 0 {
                    s -= a[r * cols + (c - rx - 1) as usize];
                }
                if c >= 0 {
                    b[r * cols + c as usize] = s / (2 * rx + 1) as f64;
                }
            }
        }
        for c in 0..cols {
            let mut s = 0.0;
            for r in -ry..rows_i {
                if r + ry < rows_i {
                    s += b[(r + ry) as usize * cols + c];
                }
                if r - ry - 1 >= 0 {
                    s -= b[(r - ry - 1) as usize * cols + c];
                }
                if r >= 0 {
                    e[r as usize * cols + c] = s / (2 * ry + 1) as f64;
                }
            }
        }
        a = e;
    }
    a
}

/// each cell of `to` and of `from` (those only in `from` listed apart), for a minute turning over
fn join(from: Lit, to: &Lit, cells: usize) -> Old {
    let mut place: Vec<Option<usize>> = vec![None; cells];
    for (n, &i) in from.at.iter().enumerate() {
        place[i] = Some(n);
    }
    let mut was = Vec::with_capacity(to.at.len());
    for &i in &to.at {
        was.push(place[i].take());
    }
    let only = from.at.iter().enumerate().filter(|&(n, &i)| place[i] == Some(n)).map(|(n, _)| n).collect();
    Old { from, was, only }
}

impl Painter for GlowClock {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        self.frame(&mut Out::Gpu(gpu, target), look)
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        self.frame(&mut Out::Cpu(frame), look)
    }
}

impl GlowClock {
    /// Work out a frame and draw it wherever it goes
    fn frame(&mut self, out: &mut Out, look: &Look) -> Option<String> {
        let (t, now, apps) = (look.t, look.now, look.apps);
        // (a still shows the time it is made at, as the web's does)
        let moment = Moment::now();
        let text = moment.time_text(self.twelve);
        if text != self.shown {
            let first = self.shown.is_empty();
            let made = self.make(&text);
            let before = std::mem::replace(&mut self.cur, made);
            self.old = if first || self.still { None } else { Some(join(before, &self.cur, self.grid.cols * self.grid.rows)) };
            self.turned_at = if first { -1e9 } else { now };
            self.shown = text;
        }
        if let Some(m) = self.fresh.messages(apps).last() {
            self.message = Some((m.colour.map(|v| v as f64), now, (m.tau as f64 / 2.0).max(1.5)));
        }
        let age = self.message.map_or(0.0, |m| now - m.1);
        if self.message.is_some_and(|m| age > m.2 * 4.0 + 3.0) {
            self.message = None;
        }
        let lit = 1.0 + 0.7 * (-apps.flash_age(now).max(0.0) / 0.6).exp();
        let born = now - self.turned_at;
        self.grid.clear();
        if self.kind == Kind::Tube { self.draw_tube(t, born, age, lit) } else { self.draw_light(t, born, age, lit) }

        let date = moment.date_text(self.twelve);
        let d = self.grid.dims();
        if self.still {
            // a still's date is in the grid: capitals, spaced out
            let spaced: Vec<char> = date.to_uppercase().chars().flat_map(|c| [c, ' ']).collect();
            let spaced = &spaced[..spaced.len().saturating_sub(1)];
            let c0 = (self.grid.cols as f64 / 2.0 - spaced.len() as f64 / 2.0).floor() as i32;
            let r = ((self.bottom + 0.1) * d.h as f64 / d.ch as f64).round() as i32;
            let ink = if self.kind == Kind::Tube { self.p.glow } else { self.grad[1] }.map(|v| v * 0.7);
            for (k, &g) in spaced.iter().enumerate() {
                self.grid.put_at(c0 + k as i32, r, g, ink);
            }
            self.grid.draw_to(out, t as f32);
            return None;
        }
        self.grid.draw_to(out, t as f32);
        // the date under the digits, then the waiting apps' dots
        let top = self.bottom * d.h as f64 + d.h as f64 * 0.075;
        let em = self.date.em as f64;
        let (dots, over) = self.dots.lay(apps, now, d.w as f64 / 2.0, top + (1.2 + 1.3 + 0.6) * em, em, look.cursor);
        self.date.paint_to(out, &date, top as f32, col(self.low.map(|v| v * 0.62), 1.0), &dots);
        over
    }
}
