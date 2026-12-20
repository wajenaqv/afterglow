//! The black lacquer wallpaper (mock: docs/ideas/materials-mockup.html,
//! "flow" look). A deep black surface of dense dark strokes following a slow
//! marbled flow, like brush marks under the gloss. Gold dust lies in veins
//! along the same flow: strokes in a vein's body, loose specks at its edges.
//! One soft light swings slowly back and forth: on the lacquer it is a faint
//! cool gloss on the strokes, and on the gold every fleck catches it at its
//! own moment.
//!
//! Reactions: a message is a pulse of the app's colour running along one line
//! of the flow, lighting the gold it passes and fading behind; a waiting app
//! is a thin thread of its own in its colour, one line of the flow, breathing
//! and catching the light; rest the cursor on it 0.8 s and it fades. A flash
//! lights all the gold.
//!
//! Drawn the world map's way: every character cell worked out on the CPU each
//! frame, then the graphics card (worldmap.wgsl) or the CPU (worldmap/cpu.rs)
//! turns the same cells into pixels, over a soft glow (worldmap/glow.rs). The
//! flow itself drifts very slowly, so it is worked out again an eighth of the
//! rows a frame.
//!
//!   ?tint=silver|green (black & gold is the default)

use super::worldmap::{cell_texture, cpu, glow};
use super::{Device, Look, Opts, Out, Painter, Target, night};
use crate::cpu::Frame;
use crate::gpu::{Dims, FULL, FontSize, Gpu, Layers, PassSpec};
use crate::noise::{hash3, smooth, vnq};
use std::f32::consts::TAU;

type Rgb = [f32; 3];

/// The font a 130th of the screen height (about 108 rows), as in the mock
const FONT: FontSize = FontSize { rows: 130.0, min: 6.0, max: 11.0, line: 1.2 };
/// Strokes `- / | \`, `=` for bright level gold, then the dust from faint to bright
const GLYPHS: &str = "-/|\\=.·+*";
/// The flow's fine lines, rows apart
const LINE_ROWS: f32 = 2.8;
/// A waiting app's thread: how far it reaches from its place, screen heights
const THREAD: f32 = 0.32;
/// A message's pulse: how fast it runs along its line (screen heights a second) and how far
const PULSE_SPEED: f32 = 0.16;
const PULSE_REACH: f32 = 0.75;
/// How much of a cell's light goes into the glow behind the characters
const WASH: f32 = 0.2;

/// palettes.js LACQUER
struct Palette {
    gold: Rgb,
    deep: Rgb,
    refl: Rgb,
    base: Rgb,
    lac: Rgb,
}

fn palette(opts: &Opts) -> Palette {
    match opts.get("tint").map_or("", String::as_str) {
        "silver" => Palette { gold: [0.82, 0.88, 1.0], deep: [0.33, 0.37, 0.49], refl: [0.91, 0.93, 1.0], base: [0.0; 3], lac: [0.47, 0.5, 0.59] },
        "green" => Palette { gold: [0.2, 1.0, 0.6], deep: [0.08, 0.43, 0.27], refl: [0.8, 1.0, 0.89], base: [0.0; 3], lac: [0.24, 0.51, 0.39] },
        _ => Palette { gold: [1.0, 0.77, 0.36], deep: [0.55, 0.35, 0.086], refl: [1.0, 0.93, 0.84], base: [0.0; 3], lac: [0.59, 0.46, 0.36] },
    }
}

/// Where waiting apps' threads and messages' lines go through: shares of the width and height
const SPOTS: [[f32; 2]; 8] = [[0.42, 0.42], [0.66, 0.66], [0.84, 0.32], [0.55, 0.25], [0.75, 0.48], [0.35, 0.72], [0.9, 0.76], [0.52, 0.56]];

fn mix(a: f32, b: f32, f: f32) -> f32 {
    a + (b - a) * f
}
fn mix3(a: Rgb, b: Rgb, f: f32) -> Rgb {
    [mix(a[0], b[0], f), mix(a[1], b[1], f), mix(a[2], b[2], f)]
}
fn fbm2(x: f32, y: f32) -> f32 {
    0.72 * vnq(x, y, 31) + 0.28 * vnq(1.97 * x + 17.1, 1.97 * y + 3.7, 32)
}

/// The flow at (x, y) (screen heights) at time t: its height, and the two warps
fn flow(x: f32, y: f32, t: f32) -> (f32, f32, f32) {
    let w1 = fbm2(0.6 * x + 0.004 * t + 3.1, 0.6 * y);
    let w2 = fbm2(0.6 * x + 8.2, 0.6 * y + 1.3 + 0.003 * t);
    (fbm2(0.8 * x + 1.9 * w1 + 4.7, 0.8 * y + 1.9 * w2 + 2.2), w1, w2)
}

/// Which stroke for a line running (tx, ty) on the screen (y down), turned by jit degrees:
/// 0 `-` 1 `/` 2 `|` 3 `\`. A `/` in a cell is steep, so the bounds sit at 30 and 77 degrees
fn stroke(tx: f32, ty: f32, jit: f32) -> u8 {
    let a = (atan2_deg(-ty, tx) + jit).rem_euclid(180.0);
    if !(30.0..150.0).contains(&a) {
        0
    } else if a < 77.0 {
        1
    } else if a < 103.0 {
        2
    } else {
        3
    }
}

/// atan2 in degrees, to about a tenth of a degree (plenty to pick one of four strokes): a
/// polynomial for atan on 0..1, then the octant
fn atan2_deg(y: f32, x: f32) -> f32 {
    let (ax, ay) = (x.abs(), y.abs());
    if ax == 0.0 && ay == 0.0 {
        return 0.0;
    }
    let (q, swap) = if ay > ax { (ax / ay, true) } else { (ay / ax, false) };
    let q2 = q * q;
    let mut a = q * (0.99997726 + q2 * (-0.33262347 + q2 * (0.19354346 + q2 * (-0.11643287 + q2 * (0.05265332 - 0.0117212 * q2)))));
    if swap {
        a = std::f32::consts::FRAC_PI_2 - a;
    }
    if x < 0.0 {
        a = std::f32::consts::PI - a;
    }
    if y < 0.0 {
        a = -a;
    }
    a.to_degrees()
}

enum Draws {
    Gpu { layers: Layers, cells: wgpu::Texture, glow: wgpu::Texture },
    Cpu(cpu::Draw),
}

/// What never changes while the screen keeps its size, one per cell
struct Fixed {
    /// a vein's width here, whether veins show here at all
    width: f32,
    presence: f32,
    /// a fleck's size, whether there is one (against the gold's amount), how
    /// well it catches the light, the cell's grain, a stroke's turn
    size: f32,
    pick: f32,
    catches: f32,
    grain: f32,
    jit: f32,
}

/// What a cell's look takes from the flow, worked out with it (an eighth of the rows a frame)
#[derive(Clone, Copy, Default)]
struct Shape {
    /// where the cell sits across the light's path
    across: f32,
    /// its light in the dark, and how much of the passing light it shows as gloss
    base: f32,
    gloss: f32,
    /// the fine streaks and the cell's grain
    m: f32,
    /// how much gold lies here
    gold: f32,
    /// the flow's stroke here: 0 `-` 1 `/` 2 `|` 3 `\`
    stroke: u8,
}

pub struct Lacquer {
    cols: usize,
    rows: usize,
    /// a cell, screen heights
    cw: f32,
    ch: f32,
    aspect: f32,
    /// a cell in CSS px
    cw_px: f32,
    ch_px: f32,
    /// the flow's phase over the fine lines
    ln: f32,
    pal: Palette,
    fixed: Vec<Fixed>,
    /// the flow: phase, and the two warps; `next` is the row it is worked out from next frame
    f1: Vec<f32>,
    w1: Vec<f32>,
    w2: Vec<f32>,
    next: usize,
    started: bool,
    /// each place's traced line: the place, when it was traced, its points
    lines: Vec<(usize, f32, Vec<(f32, f32, f32, f32, f32)>)>,
    shapes: Vec<Shape>,
    /// what goes to the screen: per cell red, green, blue and the glyph's slot (0 blank)
    cell: Vec<u8>,
    wash: Vec<glow::Px>,
    spare: Vec<glow::Px>,
    picture: Vec<[f32; 4]>,
    /// this frame's threads and pulses, per cell: strength, glyph and which line (index into
    /// `lines`); `touched` lists the cells to clear next frame
    over_k: Vec<f32>,
    over_g: Vec<u8>,
    over_l: Vec<u8>,
    touched: Vec<usize>,
    /// the waiting app the cursor is resting on, since when (its thread dims)
    resting: Option<(String, f64)>,
    draws: Draws,
}

pub fn lacquer(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    Box::new(Lacquer::new(Some(gpu), to, opts))
}
/// The same drawn on the CPU
pub fn lacquer_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(Box::new(Lacquer::new(None, to, opts)))
}

impl Lacquer {
    fn new(gpu: Device, to: Target, opts: &Opts) -> Lacquer {
        let dims = Dims::new(to.px_w, to.px_h, to.dpr, FONT);
        let (cols, rows) = (dims.cols as usize, dims.rows as usize);
        let n = cols * rows;
        let (cw, ch) = (dims.cw / dims.h, dims.ch / dims.h);
        let fixed = (0..n)
            .map(|k| {
                let (i, j) = ((k % cols) as i32, (k / cols) as i32);
                let (x, y) = ((i as f32 + 0.5) * cw, (j as f32 + 0.5) * ch);
                Fixed {
                    width: 0.03 + 0.08 * vnq(2.2 * x + 1.5, 2.2 * y + 3.3, 33),
                    presence: smooth(0.2, 0.45, vnq(0.9 * x + 4.0, 0.9 * y + 7.0, 34)),
                    size: hash3(i * 7 + 5, j + 71, 35),
                    pick: hash3(i + 913, j * 3 + 17, 36),
                    catches: 0.3 + 0.7 * hash3(i * 5 + 3, j * 11 + 1, 37).powf(1.5),
                    grain: 0.9 + 0.2 * hash3(i, j, 38),
                    jit: (hash3(i * 3, j * 7, 39) - 0.5) * 20.0,
                }
            })
            .collect();
        let draws = match gpu {
            Some(gpu) => {
                let cells = cell_texture(gpu, &dims, wgpu::TextureFormat::Rgba8Unorm);
                let glow = cell_texture(gpu, &dims, FULL);
                // the world map's picture: crisp characters over a soft glow (and no city halos)
                let parts = [include_str!("../common.wgsl"), "const DIRECT = true;\nconst BYTES = true;\nconst SOFT = false;\nconst CRT = false;\n", include_str!("../night.wgsl"), include_str!("worldmap.wgsl")];
                let passes = [PassSpec { entry: "fs_map", uniform: true, out: &[], ins: &[(1, 0), (3, 1)], atlas: Some(2), sampler: None }];
                let views = vec![cells.create_view(&Default::default()), glow.create_view(&Default::default())];
                Draws::Gpu { layers: Layers::new(gpu, to.format, dims, "lacquer", &parts, GLYPHS, &[], views, &passes, night::X_LEN), cells, glow }
            }
            None => Draws::Cpu(cpu::Draw::new(&dims, GLYPHS)),
        };
        Lacquer {
            cols,
            rows,
            cw,
            ch,
            aspect: dims.w / dims.h,
            cw_px: dims.cw,
            ch_px: dims.ch,
            ln: TAU / (LINE_ROWS * ch * 1.4),
            pal: palette(opts),
            fixed,
            f1: vec![0.0; n],
            w1: vec![0.0; n],
            w2: vec![0.0; n],
            next: 0,
            started: false,
            lines: Vec::new(),
            shapes: vec![Shape::default(); n],
            cell: vec![0; n * 4],
            wash: vec![[0.0; 4]; n],
            spare: Vec::new(),
            picture: vec![[0.0; 4]; n],
            over_k: vec![0.0; n],
            over_g: vec![0; n],
            over_l: vec![0; n],
            touched: Vec::new(),
            resting: None,
            draws,
        }
    }

    /// Work the flow out again for some rows (all of them the first time)
    fn refresh(&mut self, t: f32) {
        let (cols, rows) = (self.cols, self.rows);
        let (from, count) = if self.started { (self.next, rows.div_ceil(8)) } else { (0, rows) };
        self.started = true;
        for r in (from..from + count).map(|r| r % rows) {
            for c in 0..cols {
                let (x, y) = ((c as f32 + 0.5) * self.cw, (r as f32 + 0.5) * self.ch);
                let (h, w1, w2) = flow(x, y, t);
                let k = r * cols + c;
                (self.f1[k], self.w1[k], self.w2[k]) = (h * self.ln, w1, w2);
            }
        }
        self.next = (from + count) % rows;
        let (cw, ch, ln) = (self.cw, self.ch, self.ln);
        for r in (from..from + count).map(|r| r % rows) {
            for c in 0..cols {
                let k = r * cols + c;
                let (x, y) = ((c as f32 + 0.5) * cw, (r as f32 + 0.5) * ch);
                let (il, ir) = (if c > 0 { k - 1 } else { k }, if c + 1 < cols { k + 1 } else { k });
                let (ju, jd) = (if r > 0 { k - cols } else { k }, if r + 1 < rows { k + cols } else { k });
                let gx = (self.f1[ir] - self.f1[il]) / (((ir - il) as f32 * cw).max(1e-6));
                let gy = (self.f1[jd] - self.f1[ju]) / ((((jd - ju) / cols) as f32 * ch).max(1e-6));
                let g = gx.hypot(gy);
                let res = smooth(2.0 * ch, 3.4 * ch, TAU / (g + 1e-6));
                let f1 = self.f1[k];
                let streak = res * (0.5 + 0.5 * f1.cos()).powi(2) + (1.0 - res) * 0.4;
                let h = f1 / ln;
                let fx = &self.fixed[k];
                // the light on the gloss: broad soft shoulders of the flow
                let fold = 0.5 + 0.5 * (TAU * 0.55 * h + 2.2 * self.w2[k] - 0.5).cos();
                // gold: veins along every fourth line or so, swelling and thinning, fading out in places
                let gold = if fx.presence < 1e-3 {
                    0.008
                } else {
                    let v = 0.5 + 0.5 * (f1 / 4.0 + 2.0 * self.w1[k]).cos();
                    let vein = smooth(1.0 - 2.2 * fx.width, 1.0 - 0.4 * fx.width, v);
                    fx.presence * (vein * 0.9 + 0.06 * smooth(0.5, 0.9, v)) + 0.008
                };
                self.shapes[k] = Shape {
                    across: 0.5 * x + 0.866 * y + 0.35 * (h - 0.5),
                    base: 0.05 + 0.03 * fold,
                    gloss: 0.45 * fold + 0.55 * fold * fold,
                    m: (0.86 + 0.14 * streak) * fx.grain,
                    gold,
                    stroke: stroke(-gy, gx, fx.jit),
                };
            }
        }
    }

    /// Place i's spot, screen heights
    fn spot(&self, i: usize) -> [f32; 2] {
        let s = SPOTS.get(i).copied().unwrap_or_else(|| [0.3 + 0.62 * hash3(i as i32, 1, 77), 0.15 + 0.7 * hash3(i as i32, 2, 77)]);
        [s[0] * self.aspect, s[1]]
    }

    /// Points along the line of the flow through `at`, both ways, out to `reach` (screen
    /// heights): (x, y, how far from `at`, the way it runs)
    fn trace_points(&self, at: [f32; 2], t: f32, reach: f32) -> Vec<(f32, f32, f32, f32, f32)> {
        let step = 0.35 * self.cw;
        let e = 0.002;
        let grad = |p: [f32; 2]| {
            let gx = (flow(p[0] + e, p[1], t).0 - flow(p[0] - e, p[1], t).0) / (2.0 * e);
            let gy = (flow(p[0], p[1] + e, t).0 - flow(p[0], p[1] - e, t).0) / (2.0 * e);
            [gx, gy]
        };
        let level = flow(at[0], at[1], t).0;
        let mut points = vec![(at[0], at[1], 0.0, 0.0, 0.0)];
        for way in [1.0f32, -1.0] {
            let mut p = at;
            let mut s = 0.0;
            while s < reach {
                let g = grad(p);
                let len = g[0].hypot(g[1]).max(1e-6);
                let (tx, ty) = (-g[1] / len * way, g[0] / len * way);
                p = [p[0] + tx * step, p[1] + ty * step];
                // back onto the line: one step of Newton's method on the flow's height
                let g = grad(p);
                let d = (flow(p[0], p[1], t).0 - level) / (g[0] * g[0] + g[1] * g[1]).max(1e-6);
                p = [p[0] - d * g[0], p[1] - d * g[1]];
                s += step;
                if p[0] < 0.0 || p[1] < 0.0 || p[0] > self.aspect || p[1] > 1.0 {
                    break;
                }
                points.push((p[0], p[1], s, tx, ty));
            }
        }
        points
    }

    /// The cells a traced line passes through: (cell, how far from its place, its stroke)
    fn raster(&self, points: &[(f32, f32, f32, f32, f32)]) -> Vec<(usize, f32, u8)> {
        points
            .iter()
            .filter(|p| p.3 != 0.0 || p.4 != 0.0)
            .filter_map(|&(x, y, s, tx, ty)| {
                let (c, r) = ((x / self.cw) as usize, (y / self.ch) as usize);
                (c < self.cols && r < self.rows).then(|| (r * self.cols + c, s, stroke(tx, ty, 0.0) + 1))
            })
            .collect()
    }

    /// Place i's line, traced out to the furthest a pulse runs; kept a second and a half
    /// (the flow barely moves in that time)
    fn line_of(&mut self, i: usize, t: f32) -> Vec<(f32, f32, f32, f32, f32)> {
        if let Some((at, points)) = self.lines.iter().find(|l| l.0 == i).map(|l| (l.1, &l.2))
            && (t - at).abs() < 1.5
        {
            return points.clone();
        }
        let points = self.trace_points(self.spot(i), t, PULSE_REACH);
        self.lines.retain(|l| l.0 != i);
        self.lines.push((i, t, points.clone()));
        points
    }

    fn frame(&mut self, out: &mut Out, look: &Look) -> Option<String> {
        let (t, now, apps) = (look.t as f32, look.now, look.apps);
        self.refresh(t);
        let (cols, rows, cw, ch) = (self.cols, self.rows, self.cw, self.ch);
        let span = 0.5 * self.aspect + 0.866;
        // the light, back and forth over about 140 s
        let lamp_pos = span * (0.5 + 0.42 * (t * 0.045 + 1.1).sin());
        let flash = apps.flash(now);
        // the cursor's cell
        let (mi, mj) = look.cursor.map_or((-99, -99), |(x, y)| ((x / self.cw_px).floor() as i32, (y / self.ch_px).floor() as i32));
        // a line of the flow through each waiting app's place, and each message's: traced from
        // the place both ways along the flow, so it is one unbroken line (never a second piece of
        // the same level elsewhere), and drawn one character a step
        let rest = |source: &str| match &self.resting {
            Some((s, since)) if s == source => 1.0 - 0.6 * (((now - since) / 0.8).min(1.0) as f32),
            _ => 1.0,
        };
        // each cell keeps the strongest line on it: strength, glyph, and the line (colour,
        // how lit, whether it is a message's pulse)
        for &c in &self.touched {
            self.over_k[c] = 0.0;
        }
        self.touched.clear();
        let mut lines: Vec<(Rgb, f32, bool)> = Vec::new();
        let mut on_thread: Vec<(usize, String)> = Vec::new();
        let mut list: Vec<(usize, Rgb, f32, Option<String>)> = apps.waiting.iter().map(|w| (w.i, w.colour, apps.lit(w, now) * rest(&w.source), Some(w.source.clone()))).collect();
        list.extend(apps.leaving.iter().map(|l| (l.i, l.colour, apps.left(l, now).max(0.0), None)));
        let mut marks: Vec<(usize, f32, u8, u8)> = Vec::new();
        for (i, colour, lit, source) in list {
            let line = lines.len().min(255) as u8;
            lines.push((colour, lit, false));
            let traced: Vec<_> = self.line_of(i, t).into_iter().filter(|p| p.2 <= THREAD).collect();
            for (cell, s, glyph) in self.raster(&traced) {
                let shape = smooth(THREAD, THREAD - 0.14, s);
                let k = shape * lit.min(1.0);
                marks.push((cell, k, glyph, line));
                // the target is the thread's shape, not its light: it dims while the cursor rests on it
                if let (Some(src), true) = (&source, shape > 0.3 && lit > 0.05) {
                    on_thread.push((cell, src.clone()));
                }
            }
        }
        // the waiting app the cursor is on: a thin line is a small target, so within a few cells counts
        let over = on_thread.iter().find(|(cell, _)| ((cell % cols) as i32 - mi).abs() <= 3 && ((cell / cols) as i32 - mj).abs() <= 2).map(|(_, s)| s.clone());
        // a message's pulse: its head runs both ways along its line, a fading trail behind
        let mut heads: Vec<([f32; 2], f32, Rgb)> = Vec::new();
        for m in &apps.messages {
            let left = apps.glow(m, now);
            if left < 0.01 {
                continue;
            }
            let head = 0.03 + PULSE_SPEED * (now - m.t0) as f32;
            let reach = (head + 0.12).min(PULSE_REACH);
            let traced: Vec<_> = self.line_of(m.i, t).into_iter().filter(|p| p.2 <= reach).collect();
            for &(x, y, s, _, _) in &traced {
                if (s - head).abs() <= 0.175 * self.cw { // one point each way: the head
                    heads.push(([x, y], left, m.colour));
                }
            }
            let line = lines.len().min(255) as u8;
            lines.push((m.colour, left, true));
            for (cell, s, glyph) in self.raster(&traced) {
                let k = ((-((s - head) / 0.045).powi(2)).exp() + 0.35 * smooth(head + 0.02, head - 0.3, s) * smooth(PULSE_REACH, PULSE_REACH - 0.15, s)) * left;
                // a pulse wins its cells over a thread
                marks.push((cell, k + 2.0, glyph, line));
            }
        }
        for (cell, k, glyph, line) in marks {
            if k > self.over_k[cell] {
                if self.over_k[cell] == 0.0 {
                    self.touched.push(cell);
                }
                (self.over_k[cell], self.over_g[cell], self.over_l[cell]) = (k, glyph, line);
            }
        }

        let pal = &self.pal;
        for j in 0..rows {
            for i in 0..cols {
                let k = j * cols + i;
                let (x, y) = ((i as f32 + 0.5) * cw, (j as f32 + 0.5) * ch);
                let fx = &self.fixed[k];
                let sh = self.shapes[k];
                let across = sh.across;
                let dl = (across - lamp_pos) / 0.45;
                let lamp = if dl.abs() < 3.2 { (-dl * dl).exp() } else { 0.0 };
                let sheen = lamp * sh.gloss;
                let l = (sh.base + 0.85 * sheen) * sh.m;
                let lk = (l * 1.4).min(1.0);
                let gloss = (sheen * 1.2).min(0.55);
                let mut rgb = mix3(pal.lac.map(|v| v * lk), pal.refl.map(|v| v * lk), gloss);
                // 0: the flow's own stroke, worked out at the end only if the cell shows
                let mut glyph = 0u8;
                let mut wash = [rgb[0] * WASH + pal.base[0] * 0.2, rgb[1] * WASH + pal.base[1] * 0.2, rgb[2] * WASH + pal.base[2] * 0.2];
                let add = |wash: &mut Rgb, c: Rgb, k: f32| {
                    wash[0] += c[0] * k;
                    wash[1] += c[1] * k;
                    wash[2] += c[2] * k;
                };

                // the gold round a pulse's head lights in its colour as it passes
                let (mut glow, mut tint, mut tc) = (0.0f32, 0.0f32, [0.0f32; 3]);
                for (at, left, colour) in &heads {
                    if (x - at[0]).abs() > 0.15 || (y - at[1]).abs() > 0.15 {
                        continue;
                    }
                    let near = 1.2 * (-(((x - at[0]).hypot(y - at[1])) / 0.05).powi(2)).exp() * left;
                    glow += near;
                    if near > tint {
                        (tint, tc) = (near, *colour);
                    }
                }

                let gold = sh.gold;
                if fx.pick < gold * 0.95 {
                    let sz = fx.size;
                    let tw = (0.5 + 0.5 * (TAU * sz * 9.0 + t * (0.25 + 0.55 * sz)).cos()).powi(10);
                    // each fleck lies at its own angle, so it catches the passing light a little early or late
                    let catch = (-((across - lamp_pos + 0.25 * (sz - 0.5)) / 0.3).powi(2)).exp() * fx.catches;
                    let gl = ((0.26 + 0.3 * sz) * (0.6 + 1.1 * tw) + 2.0 * catch + 1.4 * glow + 1.5 * flash).min(1.25);
                    let kk = gl.min(1.0);
                    rgb = mix3(pal.deep, pal.gold, kk).map(|c| c * (0.35 + 0.65 * kk));
                    if gl > 1.0 {
                        rgb = mix3(rgb, [1.0; 3], (gl - 1.0) * 0.8);
                    }
                    if tint > 0.01 {
                        let s = 0.4 + 0.7 * kk;
                        rgb = mix3(rgb, tc.map(|c| c * s), (tint * 1.2).min(1.0));
                    }
                    // the body of a vein is strokes along the flow, its loose edges specks
                    glyph = if gold > 0.45 {
                        if sh.stroke == 0 && gl > 0.95 { 5 } else { sh.stroke + 1 }
                    } else if gl < 0.42 {
                        6
                    } else if gl < 0.8 {
                        7
                    } else if gl < 1.05 {
                        8
                    } else {
                        9
                    };
                    add(&mut wash, rgb, 0.22);
                }
                // the light warms the black only round the gold
                add(&mut wash, pal.gold, 0.1 * lamp * (gold * 1.8).min(1.0));
                if tint > 0.01 {
                    add(&mut wash, tc, 0.1 * glow.min(1.0));
                }
                // the thread over everything: strokes in the app's colour, catching the light like the gold
                let (mark, mark_line) = (self.over_k[k], lines.get(self.over_l[k] as usize).copied());
                if let (true, Some((colour, lit, false))) = (mark > 0.05 && mark < 2.0, mark_line) {
                    let (strength, g) = (mark, self.over_g[k]);
                    let lit = (0.6 + 0.25 * lit + 0.6 * lamp).min(1.15);
                    let k = (strength * 1.3).min(1.0);
                    rgb = mix3(rgb, colour.map(|c| c * lit), k);
                    glyph = g;
                    add(&mut wash, colour, 0.14 * k);
                }
                // and the message's pulse over that
                if let (true, Some((colour, _, true))) = (mark > 2.05, mark_line) {
                    let (strength, g) = (mark - 2.0, self.over_g[k]);
                    let lit = 0.5 + 0.9 * strength;
                    let k = strength.min(1.0);
                    rgb = mix3(rgb, mix3(colour, [1.0; 3], 0.25 * smooth(0.8, 1.2, strength)).map(|c| c * lit.min(1.2)), k);
                    glyph = g;
                    add(&mut wash, colour, 0.2 * k);
                }
                let byte = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
                let shown = rgb[0] + rgb[1] + rgb[2] >= 6.0 / 255.0;
                let glyph = match (shown, glyph) {
                    (false, _) => 0,
                    (true, 0) => sh.stroke + 1,
                    (true, g) => g,
                };
                self.cell[k * 4..k * 4 + 4].copy_from_slice(&[byte(rgb[0]), byte(rgb[1]), byte(rgb[2]), glyph]);
                self.wash[k] = [wash[0], wash[1], wash[2], 0.0];
            }
        }
        // the glow: the wash blurred about 1.4 cells
        let full = glow::Part { x0: 0, y0: 0, x1: cols, y1: rows };
        glow::blur(&mut self.wash, &mut self.spare, cols, full, 1.4, 1.4 * self.cw_px / self.ch_px);
        for (p, w) in self.picture.iter_mut().zip(&self.wash) {
            *p = [w[0], w[1], w[2], 0.0];
        }
        match (&mut self.draws, out) {
            (Draws::Gpu { layers, cells, glow }, Out::Gpu(gpu, target)) => {
                let size = wgpu::Extent3d { width: cols as u32, height: rows as u32, depth_or_array_layers: 1 };
                let rows_of = |bytes: usize| wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some((cols * bytes) as u32), rows_per_image: None };
                gpu.queue.write_texture(cells.as_image_copy(), &self.cell, rows_of(4), size);
                gpu.queue.write_texture(glow.as_image_copy(), bytemuck::cast_slice(&self.picture), rows_of(16), size);
                // no halos (worldmap.wgsl's city lights)
                layers.draw(gpu, target, t, 0.0, 0.0, &[[0.0; 4]]);
            }
            (Draws::Cpu(draw), Out::Cpu(frame)) => draw.draw(frame, &self.cell, &self.picture, &[], [0.0; 3]),
            _ => {}
        }
        // the resting cursor dims its thread
        match (&over, &self.resting) {
            (Some(s), Some((r, _))) if s == r => {}
            (Some(s), _) => self.resting = Some((s.clone(), now)),
            (None, _) => self.resting = None,
        }
        over
    }
}

impl Painter for Lacquer {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        self.frame(&mut Out::Gpu(gpu, target), look)
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        self.frame(&mut Out::Cpu(frame), look)
    }
}
