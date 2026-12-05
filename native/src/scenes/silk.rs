//! Silk and drape (src/wallpapers/silk.js): a sheet of sheer silk,
//! see-through, glowing where it folds over itself. It is a surface made of
//! points of light lying on its threads: where the cloth turns edge-on the
//! points crowd together, so every fold draws its own bright line. Two
//! shapes: a veil falling down the screen (silk), and a drape gathered at one
//! point with its folds fanning out below.
//!
//! Reactions live on the cloth, so they fold with it: a message is the app's
//! colour sliding down it, every waiting app keeps a patch lit in its colour,
//! breathing (rest the cursor on it to mark it seen), and a flash lights it all.

use super::points::{FIRST, Points};
use super::techy;
use super::{Look, Opts, Painter, Target};
use crate::gpu::Gpu;

const POINTS: u32 = 420_000;
const MAX: usize = 12; // patches of colour at once

struct Silk {
    points: Points,
    drape: bool,
    a: [f32; 3],
    b: [f32; 3],
}

fn c(r: u8, g: u8, b: u8) -> [f32; 3] {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
}

fn make(gpu: &Gpu, to: Target, opts: &Opts, drape: bool) -> Box<dyn Painter> {
    // silk is purple to pink, drape blues by default; drape's "pink" is silk's natural
    let tint = opts.get("tint").map_or("natural", String::as_str);
    let tint = match (drape, tint) {
        (true, "natural" | "") => "cool",
        (true, "pink") => "natural",
        (_, other) => other,
    };
    // palettes.js SILK: the two hues it runs between
    let (a, b) = match tint {
        "cool" => (c(70, 110, 255), c(85, 220, 225)),
        "warm" => (c(255, 90, 80), c(255, 180, 90)),
        "grey" => (c(150, 156, 170), c(235, 237, 243)),
        "green" => (c(51, 255, 153), c(125, 255, 192)),
        _ => (c(125, 85, 255), c(255, 85, 155)),
    };
    // soft: else its short characters stripe the cloth
    let points = Points::new(gpu, to, if drape { "drape" } else { "silk" }, true, include_str!("silk.wgsl"), FIRST, 1);
    Box::new(Silk { points, drape, a, b })
}
pub fn silk(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    make(gpu, to, opts, opts.get("shape").is_some_and(|s| s == "drape"))
}
pub fn drape(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    make(gpu, to, opts, true)
}

fn wander(a: f64, b: f64) -> f64 {
    0.5 * a.sin() + 0.3 * (1.7 * a + b).sin() + 0.2 * (2.9 * a - 1.3 * b).sin()
}

impl Silk {
    /// A waiting app's spot on the cloth: across (v) and along (w)
    fn spot(&self, i: usize) -> (f64, f64) {
        (0.14 + 0.72 * ((i as f64 * 0.618 + 0.22) % 1.0), if self.drape { 0.42 } else { 0.28 } + 0.4 * ((i as f64 * 0.381 + 0.35) % 1.0))
    }
    /// The cloth (silk.wgsl cloth): v across, w along -> the place on the screen in heights
    fn cloth(&self, v: f64, w: f64, t: f64, cx: f64, sx: f64) -> (f64, f64) {
        let s = v * 2.0 - 1.0;
        if self.drape {
            let r = w * 1.35;
            let open = 0.1 + 0.95 * r.powf(0.8);
            let ph = s * 9.5 + 0.9 * (r * 2.6 - t * 0.08 + s * 2.0).sin() + t * 0.03;
            let an = s * 0.62 * (0.55 + 0.45 * r) + 0.05 * wander(r * 2.0 - t * 0.06, 3.0);
            return (cx + sx * (an.sin() * r * 1.05 + 0.075 * open * ph.sin() + 0.022 * open * (2.3 * ph + r * 3.0).sin() + 0.04 * (t * 0.07 + r * 2.0).sin()), -0.1 + an.cos() * r * 0.92 + 0.05 * open * (ph + 0.6).cos() * r);
        }
        let y = w * 1.36 - 0.18;
        let f = 7.5 * s + 3.0 * y - t * 0.11;
        (cx + sx * (0.16 * wander(y * 2.0 - t * 0.07, 1.0) + s * (0.36 + 0.07 * (y * 1.7 + t * 0.06).sin()) + 0.1 * f.sin() + 0.05 * (15.0 * s - 4.2 * y + t * 0.08).sin() + 0.02 * (29.0 * s + 5.0 * y).sin()), y + 0.05 * (4.0 * s + 2.0 * y + t * 0.09).sin())
    }
}

impl Painter for Silk {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        let (t, now, apps) = (look.t, look.now, look.apps);
        let d = self.points.layers.dims;
        let aspect = (d.w / d.h) as f64;
        let tall = aspect < 1.0;
        let cx = aspect * if tall { 0.52 } else { 0.6 };
        // a portrait screen: a narrower sheet
        let sx = match (tall, self.drape) {
            (false, _) => 1.0,
            (true, true) => 0.42,
            (true, false) => 0.56,
        };
        // patches of colour on the cloth
        let (mut at, mut hue) = (vec![[0f32; 4]; MAX], vec![[0f32; 4]; MAX]);
        let mut n = 0;
        let mut add = |v: f64, w: f64, dv: f32, dw: f32, colour: [f32; 3], k: f32| {
            if n < MAX && k >= 0.01 {
                at[n] = [v as f32, w as f32, dv, dw];
                hue[n] = [colour[0], colour[1], colour[2], k];
                n += 1;
            }
        };
        for w in &apps.waiting {
            let (v, along) = self.spot(w.i);
            add(v, along, 0.07, 0.13, w.colour, apps.lit(w, now));
        }
        for m in &apps.messages {
            add(self.spot(m.i).0, -0.05 + 0.24 * (now - m.t0), 0.1, 0.16, m.colour, (1.6 * apps.glow(m, now)).min(1.0));
        }
        let (threads, gain) = if self.drape { (240.0, 0.52) } else { (260.0, 0.55) };
        let gain = gain * (1.0 + 0.9 * apps.flash(now)) * (d.cols * d.rows) as f32 / POINTS as f32 / sx as f32;
        let mut x = vec![[t as f32, aspect as f32, cx as f32, sx as f32], [gain, n as f32, if self.drape { 1.0 } else { 0.0 }, threads], [self.a[0], self.a[1], self.a[2], 0.0], [self.b[0], self.b[1], self.b[2], 0.0]];
        x.extend(at);
        x.extend(hue);
        self.points.draw(gpu, target, t as f32, &[(POINTS, x)]);
        techy::over(look.cursor, d.h, &apps.waiting, |w| {
            let (v, along) = self.spot(w.i);
            self.cloth(v, along, t, cx, sx)
        }, 0.09)
        .map(|w| w.source.clone())
    }
}
