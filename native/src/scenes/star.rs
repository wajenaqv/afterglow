//! Star: one star up close, so large that only its curve shows, rising from the
//! bottom of the screen into the black. Its edge burns, its face smoulders in
//! fine bright threads that fade towards us, thin rays stream off it, and here
//! and there an arcade of light stands on the edge: a row of fine arches that
//! rises slowly, glows and sinks back.
//!
//! Reactions: a message raises an arcade in the app's colour, which spreads
//! along the edge from its feet; a waiting app raises an arcade
//! of its own, which after a while settles into a glow of its colour on the edge
//! (rest the cursor on either to mark it seen, and it goes); a flash brightens
//! everything.

mod cpu;

use std::f64::consts::{FRAC_PI_2, PI};

use super::lumen::Lumen;
use super::{Device, Look, Opts, Painter, Target, techy};
use crate::apps::LEAVE;
use crate::cpu::Frame;
use crate::gpu::Gpu;
use crate::noise::hash;

/// Points spread over the screen, and in each arcade
const FACE: u32 = 170_000;
const ARCADE: u32 = 3600;
/// Arcades at once: two rows of numbers each (points.rs SLOT holds 32)
const MOST: usize = 13;
/// The star's turning, radians a second
const ROLL: f64 = 0.009;
/// Where waiting apps' arcades stand, from the top of the curve (radians), and the star's own
const SEATS: [f64; 8] = [0.3, -0.24, -0.58, 0.04, -0.82, 0.5, -0.42, -0.08];
const OWN: [f64; 4] = [-0.4, 0.16, -0.7, 0.42];
/// Where a message from an app that isn't waiting raises one
const PASSING: [f64; 5] = [-0.32, 0.1, -0.66, 0.36, -0.12];
/// A waiting app's arcade: how high, and half the distance between its feet (star radii)
const HIGH: f64 = 0.125;
const WIDE: f64 = 0.075;
/// How far its colour spreads along the edge past its feet (radians)
const POOL: f64 = 0.05;
/// Seconds a waiting app's arcade stands, and then takes to settle into a glow
const STANDS: f64 = 45.0;
const SETTLES: f64 = 15.0;
/// How near a cursor counts as on one, in screen heights
const REACH: f64 = 0.09;

type Rgb = [f32; 3];
/// palettes.js STAR
struct Palette {
    deep: Rgb,
    edge: Rgb,
    hot: Rgb,
    arches: Rgb,
}
fn palette(opts: &Opts) -> Palette {
    let c = |r: u8, g: u8, b: u8| [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0];
    match opts.get("tint").map(String::as_str) {
        Some("cool") => Palette { deep: c(30, 60, 190), edge: c(80, 160, 255), hot: c(215, 240, 255), arches: c(120, 130, 255) },
        Some("warm") => Palette { deep: c(170, 70, 10), edge: c(255, 180, 60), hot: c(255, 238, 190), arches: c(255, 150, 50) },
        Some("grey") => Palette { deep: c(90, 94, 106), edge: c(190, 195, 208), hot: c(250, 250, 255), arches: c(170, 176, 192) },
        Some("green") => Palette { deep: c(0, 100, 66), edge: c(51, 230, 145), hot: c(210, 255, 232), arches: c(30, 200, 140) },
        _ => Palette { deep: c(205, 28, 40), edge: c(255, 108, 34), hot: c(255, 208, 124), arches: c(255, 84, 58) },
    }
}

fn smooth(a: f64, b: f64, v: f64) -> f64 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Where the star is on a screen this wide (in screen heights)
#[derive(Clone, Copy)]
struct Place {
    aspect: f64,
    size: f64,
    cx: f64,
    cy: f64,
    /// how close together the arcades stand (1: as SEATS has them), and their size to match
    spread: f64,
    arcades: f64,
}
impl Place {
    fn on(aspect: f64) -> Place {
        let tall = aspect < 1.0;
        // the narrower the screen, the less of the edge shows
        let spread = ((0.3 * aspect - 0.06) / 0.5).clamp(0.46, 1.0);
        Place { aspect, size: if tall { 0.72 } else { 1.0 }, cx: if tall { 0.56 } else { 0.7 } * aspect, cy: if tall { 1.28 } else { 1.5 }, spread, arcades: spread.max(0.65) }
    }
    /// An angle from the top of the curve as an angle round the star
    fn angle(&self, from_top: f64) -> f64 {
        from_top * self.spread - FRAC_PI_2
    }
    fn seat(&self, i: usize) -> f64 {
        self.angle(SEATS[i % SEATS.len()])
    }
    /// The middle of a waiting app's arcade on the screen, in screen heights
    fn middle(&self, i: usize) -> (f64, f64) {
        let (r, a) = (self.size * (1.0 + 0.42 * HIGH * self.arcades), self.seat(i));
        (self.cx + r * a.cos(), self.cy + r * a.sin())
    }
}

struct Star {
    lumen: Lumen,
    palette: Palette,
    place: Place,
    /// how high each seat's arcade stood in the last frame (0..1), for one that is seen to sink from
    stood: [f64; SEATS.len()],
    /// the CPU's points
    burning: Option<Box<cpu::Burning>>,
}

pub fn star(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    make(Some(gpu), to, opts)
}
pub fn star_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(make(None, to, opts))
}
fn make(gpu: Device, to: Target, opts: &Opts) -> Box<dyn Painter> {
    let head = format!("const PI = {PI:?};\nconst FACE = {FACE};\nconst ARCADE = {ARCADE};\nconst ROLL = {ROLL:?};\n");
    let lumen = Lumen::new(gpu, to, "star", &(head + include_str!("star.wgsl")), 125.0, 0.5);
    let place = Place::on((lumen.dims.w / lumen.dims.h) as f64);
    let burning = gpu.is_none().then(|| Box::new(cpu::Burning::new(lumen.first(), place)));
    Box::new(Star { stood: [0.0; SEATS.len()], place, lumen, palette: palette(opts), burning })
}

impl Painter for Star {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        let (numbers, arcades, over) = self.frame(look);
        self.lumen.paint(gpu, target, look.t as f32, FACE + ARCADE * arcades, numbers);
        over
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        let (numbers, arcades, over) = self.frame(look);
        if let Some(burning) = &mut self.burning {
            let light = burning.light(self.lumen.first(), &numbers, arcades as usize);
            self.lumen.paint_cpu(frame, light);
        }
        over
    }
}

impl Star {
    /// A frame's numbers (star.wgsl x[1..]), how many arcades are in them, and the waiting app under the cursor
    fn frame(&mut self, look: &Look) -> (Vec<[f32; 4]>, u32, Option<String>) {
        let (now, apps, place, p) = (look.now, look.apps, self.place, &self.palette);
        for w in &apps.waiting {
            let age = now - w.born;
            self.stood[w.i % SEATS.len()] = smooth(0.0, 1.6, age) * (1.0 - smooth(STANDS, STANDS + SETTLES, age));
        }
        let stood = self.stood;
        let mut arcades: Vec<[f32; 4]> = Vec::new();
        let mut raise = |at: [f64; 4], c: Rgb, strength: f64| {
            if strength > 0.01 && arcades.len() < 2 * MOST {
                arcades.push([at[0], at[1] * place.arcades, at[2] * place.arcades, at[3]].map(|v| v as f32));
                arcades.push([c[0], c[1], c[2], strength as f32]);
            }
        };
        for w in &apps.waiting {
            raise([place.seat(w.i), WIDE, HIGH * stood[w.i % SEATS.len()], POOL], w.colour, 1.25 * apps.lit(w, now) as f64);
        }
        for m in &apps.messages {
            let (age, glow) = (now - m.t0, apps.glow(m, now) as f64);
            let angle = if m.i < 8 { place.seat(m.i) } else { place.angle(PASSING[(m.i - 8) % PASSING.len()]) };
            raise([angle, 0.095, 0.18 * smooth(0.0, 2.2, age) * (0.5 + 0.5 * glow), 0.03 + 0.09 * age], m.colour, 1.35 * glow);
        }
        for l in &apps.leaving {
            let k = 1.0 - smooth(0.0, LEAVE, now - l.t0);
            raise([place.seat(l.i), WIDE, HIGH * k * stood[l.i % SEATS.len()], POOL], l.colour, 1.25 * k);
        }
        // the star's own: each place raises one, lets it sink, then another near there
        for (n, from_top) in OWN.iter().enumerate() {
            let life = 46.0 + 7.0 * n as f64;
            let u = look.t / life + n as f64 * 0.31;
            let (k, x) = (u.floor() as i32, u.fract());
            let big = hash(k, n as i32, 4);
            let angle = place.angle(from_top + (hash(k, n as i32, 3) - 0.5) * 0.14) + (x - 0.5) * life * ROLL * 0.5;
            let up = (PI * x).sin().powf(1.2);
            // it makes way for a waiting app's near it
            let mut room = 1.0;
            for w in apps.waiting.iter().filter(|w| (place.seat(w.i) - angle).abs() < 0.17) {
                room = f64::min(room, 1.0 - smooth(0.0, 1.2, now - w.born));
            }
            for l in apps.leaving.iter().filter(|l| (place.seat(l.i) - angle).abs() < 0.17) {
                room = f64::min(room, smooth(0.0, LEAVE, now - l.t0));
            }
            let which = 1 + (k * 4 + n as i32) % 1000;
            raise([angle, 0.05 + 0.055 * big, (0.11 + 0.15 * big) * up, -which as f64], p.arches, 0.95 * smooth(0.1, 0.5, up) * room);
        }
        let n = arcades.len() as u32 / 2;
        let gain = 1.724 * place.aspect as f32 * self.lumen.gain(1.0, FACE);
        let mut numbers = vec![[look.t as f32, place.size as f32, gain, apps.flash(now)], [place.cx as f32, place.cy as f32, n as f32, place.aspect as f32]];
        numbers.extend([p.deep, p.edge, p.hot].map(|c| [c[0], c[1], c[2], 0.0]));
        numbers.extend(arcades);
        let over = techy::over(look.cursor, self.lumen.dims.h, &apps.waiting, |w| place.middle(w.i), REACH).map(|w| w.source.clone());
        (numbers, n, over)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Waiting apps' arcades stand on the screen, and no two in the same place
    #[test]
    fn arcades_stand_on_the_screen_and_apart() {
        for aspect in [32.0 / 9.0, 21.0 / 9.0, 16.0 / 9.0, 16.0 / 10.0, 4.0 / 3.0, 1.0, 0.99, 3.0 / 4.0, 9.0 / 16.0] {
            let place = Place::on(aspect);
            for i in 0..SEATS.len() {
                let a = place.middle(i);
                assert!(a.0 > 0.04 && a.0 < aspect - 0.04 && a.1 > 0.02 && a.1 < 0.98, "{i} on {aspect}: {a:?}");
                for j in 0..i {
                    let b = place.middle(j);
                    assert!((a.0 - b.0).hypot(a.1 - b.1) > 0.04, "{i} and {j} on {aspect}");
                }
            }
        }
    }
}
