//! Galaxy: one spiral galaxy made of specks of light, tilted like the planet,
//! turning slowly.
//!
//! Every star keeps its own distance from the middle and goes round, faster
//! further in. The arms are not the same stars for ever: they are where stars
//! are lit as they pass through, so the spiral never winds itself up. Light is
//! combed into filaments along the arms, dark dust lies on their inner edges
//! and crosses in front of the core, clusters of new stars are strung along
//! them, and the near side is larger than the far one.
//!
//! Reactions: a message runs outwards from the core in the app's colour; a
//! waiting app is a stretch of an arm whose own stars take its colour (rest the
//! cursor on it to mark it seen); a flash brightens everything.

mod cpu;

use std::f64::consts::{PI, TAU};

use super::lumen::Lumen;
use super::{Device, Look, Opts, Painter, Target, techy};
use crate::cpu::Frame;
use crate::gpu::Gpu;

/// Points in the galaxy
const STARS: u32 = 184_000;
/// Waiting apps and messages at once: two rows of numbers each (points.rs SLOT holds 32)
const MARKS: usize = 11;
/// How tightly the arms wind, and how fast the spiral turns (radians a second)
const WIND: f64 = 2.9;
const TURN: f64 = 0.024;
/// How far the disc leans back, how far it is rolled over, and how much larger its near side is
const TILT: f64 = 1.09;
const ROLL: f64 = -0.42;
const NEAR: f64 = 0.2;
/// How far along its arm a waiting app reaches either side (radians, half way out)
const HELD: f64 = 0.34;
/// How near a cursor counts as on a waiting app's stretch of arm, in screen heights
const REACH: f64 = 0.07;

/// Where the waiting apps sit: how far out, and on which arm (far enough apart along it never to mix)
const SEATS: [[f64; 2]; 8] = [[0.44, 0.0], [0.61, 1.0], [0.84, 0.0], [0.31, 1.0], [0.61, 0.0], [0.44, 1.0], [0.84, 1.0], [0.31, 0.0]];

type Rgb = [f32; 3];
/// palettes.js GALAXY: the core, the warm light round it, the arms, their far ends, the clusters
fn palette(opts: &Opts) -> [Rgb; 5] {
    let c = |r: u8, g: u8, b: u8| [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0];
    match opts.get("tint").map(String::as_str) {
        Some("cool") => [c(235, 246, 255), c(130, 190, 255), c(70, 130, 255), c(40, 190, 235), c(150, 245, 255)],
        Some("warm") => [c(255, 236, 184), c(255, 172, 80), c(255, 104, 60), c(205, 50, 80), c(255, 205, 120)],
        Some("grey") => [c(252, 252, 255), c(205, 209, 220), c(160, 166, 182), c(112, 120, 140), c(245, 247, 255)],
        Some("green") => [c(230, 255, 242), c(120, 255, 190), c(40, 215, 135), c(0, 140, 110), c(190, 255, 224)],
        _ => [c(255, 214, 160), c(255, 128, 120), c(150, 120, 255), c(76, 130, 255), c(255, 105, 180)],
    }
}

/// Where the galaxy is on a screen this wide (in screen heights): its size and middle
#[derive(Clone, Copy)]
struct Place {
    size: f64,
    cx: f64,
    cy: f64,
}
impl Place {
    fn on(aspect: f64) -> Place {
        // the larger near side reaches further down than the far one does up: the
        // core sits above the middle, so the space over and under the galaxy is even
        let size = 0.66 * (0.74 * aspect).min(1.0);
        Place { size, cx: 0.5 * aspect, cy: 0.5 - 0.09 * size }
    }
    /// The middle of a waiting app's stretch of arm on the screen, in screen heights: it turns with the arms (galaxy.wgsl `seen`)
    fn seat(&self, i: usize, turn: f64) -> (f64, f64) {
        let [r, arm] = SEATS[i % SEATS.len()];
        let an = arm * PI + 0.2 - WIND * (r + 0.03).ln() + turn;
        let k = self.size * (1.0 + NEAR * r * an.sin() * TILT.sin());
        let (x, y) = (r * an.cos(), r * an.sin() * TILT.cos());
        (self.cx + k * (x * ROLL.cos() - y * ROLL.sin()), self.cy + k * (x * ROLL.sin() + y * ROLL.cos()))
    }
}

struct Galaxy {
    lumen: Lumen,
    palette: [Rgb; 5],
    place: Place,
    /// the CPU's stars
    stars: Option<Box<cpu::Stars>>,
}

pub fn galaxy(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    make(Some(gpu), to, opts)
}
pub fn galaxy_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(make(None, to, opts))
}
fn make(gpu: Device, to: Target, opts: &Opts) -> Box<dyn Painter> {
    let head = format!("const PI = {PI:?};\nconst STARS = {STARS};\nconst WIND = {WIND:?};\nconst TILT = {TILT:?};\nconst ROLL = {ROLL:?};\nconst NEAR = {NEAR:?};\n");
    let lumen = Lumen::new(gpu, to, "galaxy", &(head + include_str!("galaxy.wgsl")), 125.0, 0.45);
    let palette = palette(opts);
    let stars = gpu.is_none().then(|| Box::new(cpu::Stars::new(&palette)));
    Box::new(Galaxy { place: Place::on((lumen.dims.w / lumen.dims.h) as f64), lumen, palette, stars })
}

impl Painter for Galaxy {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        let (numbers, _, over) = self.frame(look);
        self.lumen.paint(gpu, target, look.t as f32, STARS, numbers);
        over
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        let (numbers, marks, over) = self.frame(look);
        if let Some(stars) = &mut self.stars {
            let light = stars.light(self.lumen.first(), &numbers, marks as usize);
            self.lumen.paint_cpu(frame, light);
        }
        over
    }
}

impl Galaxy {
    /// A frame's numbers (galaxy.wgsl x[1..]), how many marks are in them, and the waiting app under the cursor
    fn frame(&self, look: &Look) -> (Vec<[f32; 4]>, u32, Option<String>) {
        let (now, apps, place) = (look.now, look.apps, self.place);
        let turn = (look.t * TURN) % TAU;
        let mut marks: Vec<[f32; 4]> = Vec::new();
        let mut mark = |at: [f64; 4], c: Rgb, strength: f32| {
            if strength > 0.01 && marks.len() < 2 * MARKS {
                marks.push(at.map(|v| v as f32));
                marks.push([c[0], c[1], c[2], strength]);
            }
        };
        let stretch = |i: usize| {
            let [r, arm] = SEATS[i % SEATS.len()];
            let along = WIND * (r + 0.03).ln();
            [along, arm * PI - along + turn, HELD * (0.5 / r).sqrt(), 0.0]
        };
        for w in &apps.waiting {
            mark(stretch(w.i), w.colour, apps.lit(w, now));
        }
        for m in &apps.messages {
            mark([0.0, 0.0, 0.03 + 0.24 * (now - m.t0), 1.0], m.colour, apps.glow(m, now));
        }
        for l in &apps.leaving {
            mark(stretch(l.i), l.colour, apps.left(l, now));
        }
        let n = marks.len() as u32 / 2;
        let gain = 5.0 * self.lumen.gain(place.size, STARS);
        let mut numbers = vec![[look.t as f32, place.size as f32, gain, apps.flash(now)], [place.cx as f32, place.cy as f32, n as f32, turn as f32]];
        numbers.extend(self.palette.map(|c| [c[0], c[1], c[2], 0.0]));
        numbers.extend(marks);
        let over = techy::over(look.cursor, self.lumen.dims.h, &apps.waiting, |w| place.seat(w.i, turn), REACH).map(|w| w.source.clone());
        (numbers, n, over)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Waiting apps' stretches of arm stay on the screen and out of each other's reach, all the way round
    #[test]
    fn waiting_apps_stay_on_the_screen_and_apart() {
        for aspect in [21.0 / 9.0, 16.0 / 9.0, 1.0, 9.0 / 16.0] {
            let place = Place::on(aspect);
            for step in 0..360 {
                let at: Vec<_> = (0..SEATS.len()).map(|i| place.seat(i, step as f64 * TAU / 360.0)).collect();
                for (i, a) in at.iter().enumerate() {
                    assert!(a.0 > 0.01 && a.0 < aspect - 0.01 && a.1 > 0.01 && a.1 < 0.99, "{i} at {step} on {aspect}: {a:?}");
                    for b in &at[..i] {
                        assert!((a.0 - b.0).hypot(a.1 - b.1) > 0.05 * place.size, "{i} at {step} on {aspect}");
                    }
                }
            }
        }
    }
}
