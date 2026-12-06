//! Magnet (src/wallpapers/magnet.js): the lines of force between a few
//! invisible poles, as strokes of light streaming along them. The poles drift
//! past each other, so the loops keep bending, parting and joining again. Two
//! strong poles, one above the other, and a weaker third that comes by and
//! pulls at them. Only lines that run from one pole to another are drawn.
//!
//! Reactions: every app with something waiting is a pole in its colour,
//! bending the field round itself; rest the cursor on it to mark it seen and it
//! lets go. A message is a pole that appears and fades over the afterglow. A
//! flash brightens every line.

use super::strands::Strands;
use super::techy::{self, Rgb, rgb64};
use super::{Device, Look, Opts, Out, Painter, Target};
use crate::cpu::Frame;
use crate::gpu::Gpu;
use crate::apps::Apps;
use crate::noise::sstep;
use std::f64::consts::TAU;

const fn c(r: u8, g: u8, b: u8) -> Rgb {
    [r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0]
}

// a strong pole's lines; the most poles; strokes on one line at most
const LINES: usize = 84;
const MAX_POLES: usize = 14;
const DASHES: i64 = 40;

struct Pole {
    x: f64,
    y: f64,
    /// its charge: lines leave the plus poles and arrive at the minus ones
    q: f64,
    /// a waiting app's or a message's colour
    colour: Option<Rgb>,
    /// the square of its dark middle's radius
    hole: f64,
}

/// A pole that lets go (its app was seen)
struct Going {
    x: f64,
    y: f64,
    q: f64,
    colour: Rgb,
    t0: f64,
}

struct Magnet {
    strands: Strands,
    plus: Rgb,
    minus: Rgb,
    /// per line, 0..1: eased in when it reaches a pole, out when it no longer does
    lit: Vec<f32>,
    going: Vec<Going>,
    gone: Vec<u64>,
    last_t: Option<f64>,
}

pub fn magnet(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    make(Some(gpu), to, opts)
}
pub fn magnet_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(make(None, to, opts))
}
fn make(gpu: Device, to: Target, opts: &Opts) -> Box<dyn Painter> {
    // palettes.js MAGNET: the two kinds of pole
    let (plus, minus) = match opts.get("tint").map(String::as_str) {
        Some("cool") => (c(110, 235, 225), c(90, 120, 255)),
        Some("warm") => (c(255, 190, 95), c(255, 85, 110)),
        Some("grey") => (c(245, 245, 250), c(140, 148, 165)),
        Some("green") => (c(125, 255, 192), c(51, 255, 153)),
        _ => (c(255, 110, 190), c(95, 145, 255)),
    };
    let strands = Strands::new(gpu, to, "magnet", MAX_POLES * LINES * DASHES as usize, 3000);
    Box::new(Magnet { strands, plus, minus, lit: vec![0.0; MAX_POLES * LINES], going: Vec::new(), gone: Vec::new(), last_t: None })
}

fn sign(i: usize) -> f64 {
    if i % 2 == 1 { 1.0 } else { -1.0 }
}

/// Where a waiting app's pole sits, drifting a little: on a ring round the
/// main poles, golden angles apart
fn place(i: usize, t: f64, a: f64) -> (f64, f64) {
    let an = i as f64 * 2.39996 + 0.5 + 0.06 * (t * 0.21 + i as f64).sin();
    let tall = a < 1.0;
    (a * if tall { 0.52 } else { 0.6 } + if tall { 0.2 } else { 0.56 } * an.cos(), 0.5 + if tall { 0.4 } else { 0.36 } * an.sin())
}

/// The field at a point; None inside a pole (a dark hole)
fn dir_at(poles: &[Pole], x: f64, y: f64) -> Option<(f64, f64)> {
    let (mut fx, mut fy) = (0.0, 0.0);
    for p in poles {
        let (dx, dy) = (x - p.x, y - p.y);
        let r2 = dx * dx + dy * dy;
        if r2 < p.hole {
            return None;
        }
        let f = p.q / (r2 + 0.0006);
        fx += f * dx;
        fy += f * dy;
    }
    Some((fx, fy))
}

impl Painter for Magnet {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        self.frame(&mut Out::Gpu(gpu, target), look)
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        self.frame(&mut Out::Cpu(frame), look)
    }
}

impl Magnet {
    /// Work out a frame and draw it wherever it goes
    fn frame(&mut self, out: &mut Out, look: &Look) -> Option<String> {
        let (t, now, a, apps) = (look.t, look.now, self.strands.aspect, look.apps);
        let s = if a < 1.0 { 0.66 } else { 1.0 }; // a portrait screen: everything a little smaller
        let first_frame = self.last_t.is_none();
        let dt = self.last_t.map_or(0.0, |last| (t - last).clamp(0.0, 0.1));
        self.last_t = Some(t);
        // a seen app's pole lets go
        for l in &apps.leaving {
            if !self.gone.contains(&l.t0.to_bits()) {
                let (x, y) = place(l.i, t, a);
                self.going.push(Going { x, y, q: sign(l.i), colour: rgb64(l.colour), t0: l.t0 });
            }
        }
        self.gone = apps.leaving.iter().map(|l| l.t0.to_bits()).collect();

        // ---- the poles ----
        let mut poles: Vec<Pole> = Vec::new();
        let mut pole = |x: f64, y: f64, q: f64, colour: Option<Rgb>| poles.push(Pole { x, y, q, colour, hole: 0.0 });
        let tall = a < 1.0;
        let (cx, wide) = (a * if tall { 0.54 } else { 0.6 }, if tall { 0.5 } else { 1.0 });
        // the two strong ones swing like a pendulum, never far from upright, never out of each other's reach
        let swing = 0.75 * (t * 0.043).sin() + 0.25 * (t * 0.071 + 1.0).sin();
        let half = if tall { 0.2 } else { 0.19 } + 0.03 * (t * 0.052 + 2.0).sin();
        let (sx, sy) = (swing.sin() * half * if tall { 0.6 } else { 1.15 }, swing.cos() * half);
        pole(cx + sx, 0.5 - sy, 1.0, None);
        pole(cx - sx, 0.5 + sy, -1.0, None);
        // the third comes by, on a long loop of its own; its pull eases to nothing where it changes sides
        pole(cx + wide * (0.36 * (t * 0.037).cos() + 0.08 * (t * 0.06).sin()), 0.5 + 0.3 * (t * 0.037 * 1.5 + 0.6).sin(), 0.55 * (1.8 * (t * 0.029 + 1.2).sin()).clamp(-1.0, 1.0), None);
        for w in &apps.waiting {
            let (x, y) = place(w.i, t, a);
            // no echo here (magnet.js trackApps echo: false): a waiting app is a charge, and echoing it would bend the field
            pole(x, y, 0.5 * sign(w.i) * Apps::lit_without_echo(w, now) as f64, Some(rgb64(w.base)));
        }
        for m in &apps.messages {
            if m.i >= 8 {
                // (a waiting app's message strengthens its own pole instead)
                let (x, y) = place(m.i, t, a);
                pole(x, y, 0.8 * sign(m.i) * apps.glow(m, now) as f64, Some(rgb64(m.colour)));
            }
        }
        for m in &apps.messages {
            if let Some(k) = apps.waiting.iter().position(|w| w.i == m.i) {
                poles[3 + k].q *= 1.0 + 1.2 * apps.glow(m, now) as f64;
            }
        }
        self.going.retain(|g| (-(now - g.t0) / 0.9).exp() >= 0.02);
        for g in &self.going {
            poles.push(Pole { x: g.x, y: g.y, q: 0.5 * g.q * (-(now - g.t0) / 0.9).exp(), colour: Some(g.colour), hole: 0.0 });
        }
        // the two strong poles take up the others' difference: with as much
        // plus as minus, every line that leaves a pole comes back to one
        let net: f64 = poles.iter().map(|p| p.q).sum();
        poles[0].q = (poles[0].q - net / 2.0).max(0.35);
        poles[1].q = (poles[1].q - net / 2.0).min(-0.35);
        for p in &mut poles {
            p.hole = (0.03 * p.q.abs().sqrt() * s).powi(2);
        }

        let flash = apps.flash(now) as f64;
        self.strands.begin(dt);
        const STEP: f64 = 0.007;
        let (gap, long) = (0.15 * s, 0.13 * s);
        let (ease, run) = (1.0 - (-dt / 0.7).exp(), t * 0.035);
        let (plus, minus) = (self.plus, self.minus);
        // a line's colour at a pole
        let tone = |p: &Pole| p.colour.unwrap_or(if p.q > 0.0 { plus } else { minus });
        let mut points: Vec<(f64, f64)> = Vec::with_capacity(700); // one line's points
        for i in 0..poles.len().min(MAX_POLES) {
            let from = &poles[i];
            if from.q < 0.04 {
                continue; // lines start at the plus poles
            }
            for l in 0..LINES {
                // a weaker pole has fewer lines: the last ones fade as it weakens
                let at = l as f64 / LINES as f64;
                let share = sstep(at - 0.02, at + 0.06, (from.q * 1.05).min(1.0));
                let line = i * LINES + l;
                if share < 0.02 {
                    self.lit[line] = 0.0;
                    continue;
                }
                // the angles in golden order, so any number of them is spread evenly
                let th = (l as f64 * 0.618034 * TAU) % TAU;
                let (mut x, mut y) = (from.x + th.cos() * from.hole.sqrt() * 1.05, from.y + th.sin() * from.hole.sqrt() * 1.05);
                let mut end: Option<&Pole> = None;
                points.clear();
                while points.len() < 700 {
                    points.push((x, y));
                    let Some((vx, vy)) = dir_at(&poles, x, y) else {
                        // the last minus pole it is inside of
                        end = poles.iter().filter(|p| p.q < 0.0 && (x - p.x).powi(2) + (y - p.y).powi(2) < p.hole).last();
                        break;
                    };
                    let v = vx.hypot(vy);
                    let v = if v == 0.0 { 1.0 } else { v };
                    x += vx / v * STEP;
                    y += vy / v * STEP;
                    if x < -0.5 || y < -0.6 || x > a + 0.5 || y > 1.6 {
                        break;
                    }
                }
                let n = points.len();
                let want = if end.is_some() { 1.0 } else { 0.0 };
                self.lit[line] = if first_frame { want } else { self.lit[line] + (want - self.lit[line]) * ease as f32 };
                let lit = self.lit[line] as f64 * share;
                if lit < 0.03 {
                    continue;
                }
                let total = (n - 1) as f64 * STEP;
                let (c0, c1) = (tone(from), end.map_or(tone(from), tone));
                let own = from.colour.is_some() || end.is_some_and(|p| p.colour.is_some());
                // strokes streaming along it, each keeping its number
                let off = run + ((l as f64 * 0.7548) % 1.0) * gap;
                let first = (-off / gap).ceil() as i64;
                let mut k = first;
                while k as f64 * gap + off < total && k < first + DASHES {
                    let s0 = k as f64 * gap + off;
                    let id = line * DASHES as usize + k.rem_euclid(DASHES) as usize;
                    k += 1;
                    if self.strands.sitting_out(id) {
                        continue;
                    }
                    let p = (n - 1).min((s0 / STEP).floor().max(0.0) as usize);
                    let u = (s0 + long * 0.7) / total.max(long);
                    let (px, py) = points[p];
                    // quiet where it leaves and arrives, and in the desktop icons' fifth
                    let k1 = sstep(-0.05, 0.08, u) * (1.0 - sstep(0.85, 1.15, u)) * (0.2 + 0.8 * sstep(0.1 * a, 0.3 * a, px)) * lit;
                    if k1 < 0.04 {
                        continue;
                    }
                    let base = techy::mixc(c0, c1, sstep(0.15, 0.85, u));
                    // long outer loops are fainter
                    let far = 1.0 - 0.5 * sstep(0.8, 2.6, total);
                    let light = (0.5 + 0.75 * far) * k1 * (1.0 + 0.8 * flash) * if own { 1.15 } else { 1.0 };
                    self.strands.add(id, px, py, long.min(total - s0 + 0.01), light, base, if own { 0.3 } else { 0.9 }, |x, y| dir_at(&poles, x, y));
                }
            }
        }
        self.strands.end(out, t as f32);
        techy::over(look.cursor, self.strands.h, &apps.waiting, |w| place(w.i, t, a), 0.08).map(|w| w.source.clone())
    }
}
