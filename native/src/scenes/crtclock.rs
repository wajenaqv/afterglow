//! The animated clock styles of the clock wallpaper, after real CRT displays
//! (src/wallpapers/crtclock.js), on the night-scene renderer:
//!
//!   radar  the sweep is the second hand. Rings, and blips for the hours (the
//!          12 marks), the hour (near the middle) and the minute (further
//!          out). A blip flashes blue-white when the sweep passes over it and
//!          cools to amber. A new message is a new contact in the app's colour.
//!   scope  an oscilloscope clock: a beam draws the face, the 12 marks and the
//!          three hands, over and over; the trace fades behind it. A new
//!          message tints the trace in the app's colour for its afterglow.
//!
//! The time and the date are a line of text under the face, the waiting apps'
//! dots under that.

use super::clock::{DateLine, Dots, col};
use super::clocktime::{self, Moment};
use super::night::{self, Flags, Grid};
use super::{Device, Look, Opts, Out, Painter, Target};
use crate::apps::Fresh;
use crate::cpu::Frame;
use crate::gpu::{Dims, FontSize, Gpu, Layers};
use crate::noise::hash;
use std::f64::consts::{PI, TAU};

const SCOPE_PERIOD: f64 = 1.6; // seconds for the beam to draw everything once

/// How the face gets drawn
enum Draws {
    /// crtclock.wgsl
    Gpu(Layers),
    /// the same light worked out in Rust (`light_cpu`), into a grid of characters
    Cpu(Grid),
}

struct CrtClock {
    draws: Draws,
    dims: Dims,
    date: DateLine,
    scope: bool,
    tint: [f64; 3],
    twelve: bool,
    still: bool,
    /// the face's centre and radius, screen heights
    cx: f64,
    cy: f64,
    r: f64,
    fresh: Fresh,
    /// a message: its colour, when (the scene's clock), how long it takes to fade
    pulse: ([f64; 3], f64, f64),
    contact: [f64; 2],
    dots: Dots,
}

/// `gpu`: None draws on the CPU
pub fn crt_clock(gpu: Device, to: Target, opts: &Opts, style: &str) -> Box<dyn Painter> {
    let scope = style == "scope";
    // natural: the green of real phosphor; the other palettes their main colour
    let tint = if opts.get("tint").is_none_or(|t| t == "natural") { [0.2, 1.0, 0.55] } else { clocktime::palette(opts)[1].map(|v| v / 255.0) };
    let size = opts.get("size").and_then(|s| s.parse::<f64>().ok()).unwrap_or(1.0).clamp(0.5, 1.6);
    let (w, h) = (to.px_w as f64 / to.dpr as f64, to.px_h as f64 / to.dpr as f64);
    let aspect = w / h;
    let r = (aspect * 0.4).min(0.32) * size;
    let font = FontSize { rows: 130.0, min: 5.0, max: 11.0, line: 1.02 };
    let (draws, dims) = match gpu {
        Some(gpu) => {
            let layers = night::lit(gpu, to, "crtclock", font, night::RAMP, Flags::default(), include_str!("crtclock.wgsl"), vec![], &[]);
            let d = layers.dims;
            (Draws::Gpu(layers), d)
        }
        None => {
            let grid = Grid::lit_cpu(to, "crtclock", font, night::RAMP, Flags::default());
            let d = grid.dims();
            (Draws::Cpu(grid), d)
        }
    };
    let em = (r * h * 0.075).clamp(13.0, 22.0) as f32;
    Box::new(CrtClock {
        draws,
        dims,
        date: DateLine::new(gpu, to, em),
        scope,
        tint,
        twelve: clocktime::twelve(opts),
        still: opts.contains_key("still"),
        cx: aspect / 2.0,
        cy: 0.44,
        r,
        fresh: Fresh::default(),
        pulse: ([0.0; 3], -1e9, 4.0),
        contact: [-9.0, -9.0],
        dots: Dots::default(),
    })
}

impl Painter for CrtClock {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        self.frame(&mut Out::Gpu(gpu, target), look)
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        self.frame(&mut Out::Cpu(frame), look)
    }
}

impl CrtClock {
    /// Work out a frame and draw it wherever it goes
    fn frame(&mut self, out: &mut Out, look: &Look) -> Option<String> {
        let (t, now, apps) = (look.t, look.now, look.apps);
        // (a still shows the time it is made at, as the web's does)
        let m = Moment::now();
        let sec = m.second as f64 + m.ms as f64 / 1000.0;
        let min = m.minute as f64 + sec / 60.0;
        let hour = (m.hour % 12) as f64 + min / 60.0;
        let angle = |share: f64| share * TAU - PI / 2.0;
        let (sec_a, min_a, hour_a) = (angle(sec / 60.0), angle(min / 60.0), angle(hour / 12.0));
        // the scope's path: the circle, 12 marks, 3 hands
        let path = TAU * self.r + 12.0 * 0.11 * self.r + (0.5 + 0.8 + 0.92) * self.r;
        let beam = (t % SCOPE_PERIOD) / SCOPE_PERIOD * path;

        if let Some(msg) = self.fresh.messages(apps).last() {
            // on the radar the contact stays three times as long
            self.pulse = (msg.colour.map(|v| v as f64), t, (msg.tau as f64 * if self.scope { 1.0 } else { 3.0 }).max(1.0));
            // radar: the contact appears somewhere between the rings
            let seed = (msg.t0.to_bits() % 100_003) as i32;
            let (a, rr) = (hash(seed, 1, 0) * TAU, self.r * (0.3 + hash(seed, 2, 0) * 0.55));
            self.contact = [self.cx + a.cos() * rr, self.cy + a.sin() * rr];
        }
        let k = (1.0 - (t - self.pulse.1) / self.pulse.2).max(0.0);
        let flash = (1.0 - apps.flash_age(now) / 0.4).max(0.0) * 0.8;
        let f = |v: f64| v as f32;
        let x = [
            [f(self.cx), f(self.cy), f(self.r), if self.scope { 1.0 } else { 0.0 }],
            [f(sec_a), f(hour_a), f(min_a), f(sec_a)],
            [f(beam), f(path), f(flash), 0.0],
            [f(self.tint[0]), f(self.tint[1]), f(self.tint[2]), 0.0],
            [f(self.pulse.0[0] * k), f(self.pulse.0[1] * k), f(self.pulse.0[2] * k), 0.0],
            [f(self.contact[0]), f(self.contact[1]), 0.0, 0.0],
            // the light every cell starts from: the page's --bg (crtclock.js uStart), black
            [0.0, 0.0, 0.0, 0.0],
        ];
        match &mut self.draws {
            Draws::Gpu(layers) => {
                if let Out::Gpu(gpu, target) = out {
                    layers.draw(gpu, target, t as f32, 0.0, 0.0, &x);
                }
            }
            Draws::Cpu(grid) => {
                light_cpu(grid, &x);
                grid.draw_to(out, t as f32);
            }
        }
        if self.still {
            return None;
        }
        // the time and date under the face, then the waiting apps' dots
        let d = self.dims;
        let (h, em) = (d.h as f64, self.date.em as f64);
        let top = (self.cy + self.r) * h + 28.0;
        let text = format!("{} · {}", m.time_text(self.twelve), m.date_text(self.twelve));
        let (dots, over) = self.dots.lay(apps, now, d.w as f64 / 2.0, top + (1.2 + 1.3 + 0.6) * em, em, look.cursor);
        self.date.paint_to(out, &text, top as f32, col(self.tint.map(|v| (v * 170.0).round()), 1.0), &dots);
        over
    }
}

// ---- the face's light on the CPU: crtclock.wgsl, line for line, in f32 as the shader has it ----

/// line half-width
const W0: f32 = 0.0055;
/// a blip just hit: blue-white
const HOT: [f32; 3] = [0.75, 0.86, 1.0];
/// its afterglow
const AMBER: [f32; 3] = [1.0, 0.6, 0.16];
/// the shader's TAU (as the shader writes it)
const TAU32: f32 = 6.2831853;

/// a modulo that stays positive
fn modp(a: f32, b: f32) -> f32 {
    a - b * (a / b).floor()
}
fn len(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}
/// distance from p to the segment a-b, and how far along it
fn seg(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> (f32, f32) {
    let (pa, ba) = ([p[0] - a[0], p[1] - a[1]], [b[0] - a[0], b[1] - a[1]]);
    let h = ((pa[0] * ba[0] + pa[1] * ba[1]) / (ba[0] * ba[0] + ba[1] * ba[1])).clamp(0.0, 1.0);
    (len(pa[0] - ba[0] * h, pa[1] - ba[1] * h), h)
}
fn line_f(d: f32) -> f32 {
    (-(d / W0) * (d / W0)).exp() + 0.22 * (-d / 0.018).exp()
}
fn add(col: &mut [f32; 3], c: [f32; 3], k: f32) {
    for j in 0..3 {
        col[j] += c[j] * k;
    }
}

/// A blip at angle `a`, `br` from the middle: flashes as the sweep passes, then cools to amber
fn blip(col: &mut [f32; 3], x: &[[f32; 4]; 7], p: [f32; 2], a: f32, br: f32, size: f32, strength: f32) {
    let b = [x[0][0] + a.cos() * br, x[0][1] + a.sin() * br];
    let d = len(p[0] - b[0], p[1] - b[1]);
    if d > size * 7.0 {
        return;
    }
    let shape = if d < size { 1.0 } else { (-(d - size) / (size * 0.7)).exp() };
    let age = modp(x[1][0] - a, TAU32) / TAU32 * 60.0; // seconds since the sweep passed
    let hot = (1.0 - age / 0.8).max(0.0);
    let warm = 0.3 + 0.7 * (-age / 14.0).exp(); // never fades out: the time stays readable
    add(col, HOT, shape * hot * 1.6 * strength);
    add(col, AMBER, shape * warm * 1.1 * strength);
}

fn radar_light(x: &[[f32; 4]; 7], p: [f32; 2]) -> [f32; 3] {
    let big_r = x[0][2];
    let tint = [x[3][0], x[3][1], x[3][2]];
    let dv = [p[0] - x[0][0], p[1] - x[0][1]];
    let r = len(dv[0], dv[1]);
    let mut col = [0.0f32; 3];
    if r > big_r * 1.3 {
        return col;
    }
    let mut ring = 0.0;
    for k in 1..=3 {
        let q = (r - big_r * k as f32 / 3.0) / W0;
        ring += (-q * q).exp();
    }
    add(&mut col, tint, ring * 0.22);
    // the sweep and the glow it leaves behind it
    if r < big_r {
        let behind = modp(x[1][0] - dv[1].atan2(dv[0]), TAU32);
        let near_d = behind.min(TAU32 - behind) * r;
        add(&mut col, tint, (-behind / 0.6).exp() * 0.28 + (-(near_d / W0) * (near_d / W0)).exp() * 0.85);
    }
    // blips: 12 hour marks, the hour, the minute, and a new contact
    for k in 0..12 {
        blip(&mut col, x, p, k as f32 / 12.0 * TAU32 - 1.5707963, big_r * 0.92, big_r * 0.018, 0.6);
    }
    blip(&mut col, x, p, x[1][1], big_r * 0.5, big_r * 0.065, 1.2);
    blip(&mut col, x, p, x[1][2], big_r * 0.78, big_r * 0.048, 1.2);
    let cd = len(p[0] - x[5][0], p[1] - x[5][1]);
    let cs = big_r * 0.04;
    if cd < cs * 7.0 {
        add(&mut col, [x[4][0], x[4][1], x[4][2]], if cd < cs { 1.0 } else { (-(cd - cs) / (cs * 0.7)).exp() } * 1.8);
    }
    add(&mut col, tint, (-r / (big_r * 0.03)).exp() * 0.6); // the centre
    col
}

/// The trace's glow and the beam's head at distance d from a line, s along the path
fn trace(x: &[[f32; 4]; 7], d: f32, s: f32) -> [f32; 2] {
    let l = x[2][1];
    let age = modp(x[2][0] - s, l) / (l / SCOPE_PERIOD as f32);
    let f = line_f(d);
    [f * (0.14 + (-age / 0.5).exp() * 0.95), f * (-age / 0.04).exp() * 1.2]
}

fn scope_light(x: &[[f32; 4]; 7], p: [f32; 2]) -> [f32; 3] {
    let c = [x[0][0], x[0][1]];
    let big_r = x[0][2];
    let dv = [p[0] - c[0], p[1] - c[1]];
    let r = len(dv[0], dv[1]);
    // every line lies inside the circle and lights only 0.06 either side of
    // it: further out there is nothing (the shader works it out to 0 anyway)
    if r > big_r + 0.06 {
        return [0.0; 3];
    }
    let mut g = [0.0f32; 2]; // glow, head
    let mut plus = |t: [f32; 2]| {
        g[0] += t[0];
        g[1] += t[1];
    };
    // the face: the circle, from 12 o'clock clockwise
    if (r - big_r).abs() <= 0.06 {
        plus(trace(x, (r - big_r).abs(), modp(dv[1].atan2(dv[0]) + 1.5707963, TAU32) * big_r));
    }
    let mut s0 = TAU32 * big_r;
    // the 12 marks, outward
    for k in 0..12 {
        let a = k as f32 / 12.0 * TAU32 - 1.5707963;
        let dir = [a.cos(), a.sin()];
        let q = seg(p, [c[0] + dir[0] * big_r * 0.86, c[1] + dir[1] * big_r * 0.86], [c[0] + dir[0] * big_r * 0.97, c[1] + dir[1] * big_r * 0.97]);
        if q.0 <= 0.06 {
            plus(trace(x, q.0, s0 + q.1 * 0.11 * big_r));
        }
        s0 += 0.11 * big_r;
    }
    // the hands, from the middle out
    for (a, length) in [(x[1][1], 0.5), (x[1][2], 0.8), (x[1][3], 0.92)] {
        let q = seg(p, c, [c[0] + a.cos() * big_r * length, c[1] + a.sin() * big_r * length]);
        if q.0 <= 0.06 {
            plus(trace(x, q.0, s0 + q.1 * length * big_r));
        }
        s0 += length * big_r;
    }
    [0, 1, 2].map(|j| (x[3][j] + x[4][j]) * g[0] + g[1])
}

/// crtclock.wgsl `sampleCell` for every cell, then each cell into a character
fn light_cpu(grid: &mut Grid, x: &[[f32; 4]; 7]) {
    let d = grid.dims();
    let (cols, rows) = (grid.cols, grid.rows);
    grid.clear();
    for r in 0..rows {
        for c in 0..cols {
            // the cell's middle in screen heights
            let p = [(c as f32 + 0.5) * d.cw / d.h, (r as f32 + 0.5) * d.ch / d.h];
            let light = if x[0][3] < 0.5 { radar_light(x, p) } else { scope_light(x, p) };
            let col = [0, 1, 2].map(|j| x[6][j] + light[j] * (1.0 + x[2][2]));
            if let Some((slot, rgb)) = night::lit_cell(col, c as i32, r as i32) {
                grid.put_bytes(r * cols + c, slot, rgb);
            }
        }
    }
}
