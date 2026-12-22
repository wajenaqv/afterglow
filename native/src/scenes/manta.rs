//! Manta: one manta ray gliding through dark water, see-through and glowing
//! like the jellyfish. Its wide wings beat very slowly, the tips trailing the
//! rest, and with each beat light runs out along them.
//!
//! Its body is a sheet: a place on it is (u, v), u from wingtip to wingtip, v
//! from the front edge to the back one. Two of them, top and belly, meet at the
//! edges. Where the sheet is seen side on it is brightest, as thin glowing
//! things are. A line of light runs down its spine, dotted ribs fan out through
//! the wings, and the wingtips leave a trail of sparks in the water.
//!
//! Reactions: a message spreads from its heart along the wings in the app's
//! colour; a waiting app is a stretch of a wing's glowing front edge that takes
//! its colour, fading back into the skin (rest the cursor on it to mark it seen);
//! a flash brightens everything.

mod cpu;

use std::f64::consts::TAU;

use super::lumen::Lumen;
use super::{Device, Look, Opts, Painter, Target, techy};
use crate::cpu::Frame;
use crate::cpu::fast::sin;
use crate::gpu::Gpu;

/// Points in all, the first of them specks in the water
const POINTS: u32 = 110_000;
const SPECKS: u32 = 420;
/// Waiting apps and messages at once: two rows of numbers each (points.rs SLOT holds 32)
const MARKS: usize = 11;
/// Seconds to one beat of the wings
const BEAT: f64 = 8.0;
/// How far along its wing a waiting app's light reaches either side, and how far back into it (the wing is 1 long)
const BAND: f64 = 0.11;
const BACK: f64 = 0.17;
/// How near a cursor counts as on a waiting app's light, in screen heights
const REACH: f64 = 0.07;

/// Where along the wings the waiting apps sit (-1 one tip, 1 the other): the first few far apart
const SEATS: [f64; 8] = [-0.46, 0.67, -0.87, 0.25, 0.87, -0.25, 0.46, -0.67];

type Rgb = [f32; 3];
/// palettes.js MANTA: its body, its wingtips, and the light that runs along it
fn palette(opts: &Opts) -> [Rgb; 3] {
    let c = |r: u8, g: u8, b: u8| [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0];
    match opts.get("tint").map(String::as_str) {
        Some("cool") => [c(50, 110, 255), c(90, 235, 255), c(210, 245, 255)],
        Some("warm") => [c(255, 90, 110), c(255, 180, 90), c(255, 230, 180)],
        Some("grey") => [c(130, 136, 152), c(205, 210, 222), c(250, 250, 255)],
        Some("green") => [c(0, 150, 110), c(51, 255, 153), c(205, 255, 230)],
        _ => [c(120, 100, 255), c(80, 215, 255), c(190, 240, 255)],
    }
}

type Turn = [[f64; 3]; 3];
fn times(a: Turn, b: Turn) -> Turn {
    a.map(|row| [0, 1, 2].map(|c| (0..3).map(|k| row[k] * b[k][c]).sum()))
}

/// How it lies in the water at a moment
#[derive(Clone, Copy)]
struct Pose {
    size: f32,
    cx: f32,
    cy: f32,
    /// its turn, towards us
    turn: [[f32; 3]; 3],
    /// where in a beat its wings are (radians), and how far they swing
    beat: f32,
    swing: f32,
}
impl Pose {
    fn at(t: f64, aspect: f64) -> Pose {
        let beat = (t * TAU / BEAT) % TAU;
        let heading = -0.62 + 0.16 * (t * 0.053).sin();
        // seen from above: forward goes up the screen, up comes towards us
        let (s, c) = (0.98 + 0.07 * (t * 0.061).sin()).sin_cos();
        let lean = [[1.0, 0.0, 0.0], [0.0, c, s], [0.0, s, -c]];
        let (s, c) = heading.sin_cos();
        let head = [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]];
        let (s, c) = (0.13 * (t * 0.053 + 1.2).sin()).sin_cos();
        let roll = [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]];
        Pose {
            size: (0.44 * (0.88 * aspect).min(1.0)) as f32,
            cx: (aspect * if aspect < 1.0 { 0.5 } else { 0.57 } + 0.05 * (t * 0.071).sin()) as f32,
            // the body rises as the wings go down
            cy: (0.47 + 0.03 * (t * 0.097 + 1.0).sin() - 0.014 * (beat - 0.9).sin()) as f32,
            turn: times(lean, times(head, roll)).map(|r| r.map(|v| v as f32)),
            beat: beat as f32,
            swing: (0.34 + 0.05 * (t * 0.13).sin()) as f32,
        }
    }
    /// manta.wgsl `sheet`: a place on its skin (right, up, forward); `side` 1 the top, -1 the belly
    fn sheet(&self, u: f32, v: f32, side: f32) -> [f32; 3] {
        self.bent(&Line::new(u), v, side * thick(v))
    }
    /// The same on a line across the wing already worked out; `thick`: how far off the middle of its body
    #[inline(always)]
    fn bent(&self, l: &Line, v: f32, thick: f32) -> [f32; 3] {
        let slope = self.swing * l.slope * sin(self.beat - 1.5 * l.s);
        let y = self.swing * l.lift * sin(self.beat - 1.5 * l.s - 0.5 * v * (1.0 - l.s)) + 0.05 * l.s + l.deep * thick;
        [l.side * (l.s - 0.16 * l.s * (slope * slope).min(1.0)), y, l.front + (l.back - l.front) * v - 0.05 * y * l.s]
    }
    fn flap(&self, s: f32, v: f32) -> f32 {
        self.swing * s.powf(1.55) * (self.beat - 1.5 * s - 0.5 * v * (1.0 - s)).sin() + 0.05 * s
    }
    fn turned(&self, p: [f32; 3]) -> [f32; 3] {
        self.turn.map(|r| r[0] * p[0] + r[1] * p[1] + r[2] * p[2])
    }
    /// A turned place on the screen, in screen heights
    fn seen(&self, q: [f32; 3]) -> (f32, f32) {
        let k = self.size / (1.0 - 0.16 * q[2]);
        (self.cx + k * q[0], self.cy - k * q[1])
    }
    /// Where a waiting app's light is on the screen: just behind the wing's front edge
    fn seat(&self, i: usize) -> (f64, f64) {
        let (x, y) = self.seen(self.turned(self.sheet(SEATS[i % SEATS.len()] as f32, 0.12, 1.0)));
        (x as f64, y as f64)
    }
}
/// What stays the same along a line across the wing, from its front edge to its back one
struct Line {
    s: f32,
    side: f32,
    /// how far it lifts and leans with the beat, and how deep the body is
    lift: f32,
    slope: f32,
    deep: f32,
    front: f32,
    back: f32,
}
impl Line {
    fn new(u: f32) -> Line {
        let s = u.abs();
        let deep = 0.105 * (-(s / 0.23) * (s / 0.23)).exp() + 0.012 * (1.0 - s);
        Line { s, side: u.signum(), lift: s.powf(1.55), slope: 1.55 * (s + 0.02).powf(0.55), deep, front: front(s), back: back(s) }
    }
}
/// How much of the body's depth there is, `v` of the way from front to back
fn thick(v: f32) -> f32 {
    (std::f32::consts::PI * v.powf(0.75)).sin().max(0.0).sqrt()
}
/// The front and back edges of the wing, `s` of the way out along it
fn front(s: f32) -> f32 {
    0.42 - 0.08 * s - 0.62 * s.powf(2.1)
}
fn back(s: f32) -> f32 {
    -0.52 - 0.06 * (-s * s / 0.006).exp() + 1.02 * s * s / (s + 0.1) - 0.75 * s * s
}

struct Manta {
    lumen: Lumen,
    palette: [Rgb; 3],
    aspect: f64,
    /// the CPU's points
    skin: Option<Box<cpu::Skin>>,
}

pub fn manta(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    make(Some(gpu), to, opts)
}
pub fn manta_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(make(None, to, opts))
}
fn make(gpu: Device, to: Target, opts: &Opts) -> Box<dyn Painter> {
    let head = format!("const SPECKS = {SPECKS};\nconst RATE = {:?};\nconst BAND = {BAND:?};\nconst BACK = {BACK:?};\n", TAU / BEAT);
    let lumen = Lumen::new(gpu, to, "manta", &(head + include_str!("manta.wgsl")), 125.0, 0.5);
    let palette = palette(opts);
    let skin = gpu.is_none().then(|| Box::new(cpu::Skin::new(&palette)));
    Box::new(Manta { aspect: (lumen.dims.w / lumen.dims.h) as f64, lumen, palette, skin })
}

impl Painter for Manta {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        let (_, numbers, over) = self.frame(look);
        self.lumen.paint(gpu, target, look.t as f32, POINTS, numbers);
        over
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        let (pose, numbers, over) = self.frame(look);
        if let Some(skin) = &mut self.skin {
            let light = skin.light(self.lumen.first(), &pose, &numbers);
            self.lumen.paint_cpu(frame, light);
        }
        over
    }
}

impl Manta {
    /// How it lies, a frame's numbers (manta.wgsl x[1..]), and the waiting app under the cursor
    fn frame(&self, look: &Look) -> (Pose, Vec<[f32; 4]>, Option<String>) {
        let (now, apps) = (look.now, look.apps);
        let pose = Pose::at(look.t, self.aspect);
        let mut marks: Vec<[f32; 4]> = Vec::new();
        let mut mark = |at: [f64; 2], c: Rgb, strength: f32| {
            if strength > 0.01 && marks.len() < 2 * MARKS {
                marks.push([at[0] as f32, at[1] as f32, 0.0, 0.0]);
                marks.push([c[0], c[1], c[2], strength]);
            }
        };
        for w in &apps.waiting {
            mark([SEATS[w.i % SEATS.len()], 0.0], w.colour, apps.lit(w, now));
        }
        for m in &apps.messages {
            mark([0.42 * (now - m.t0), 1.0], m.colour, apps.glow(m, now));
        }
        for l in &apps.leaving {
            mark([SEATS[l.i % SEATS.len()], 0.0], l.colour, apps.left(l, now));
        }
        let gain = 4.2 * self.lumen.gain(pose.size as f64, POINTS);
        let mut numbers = vec![[look.t as f32, pose.size, gain, apps.flash(now)], [pose.cx, pose.cy, pose.beat, pose.swing]];
        let more = [self.aspect as f32, (marks.len() / 2) as f32, 0.0];
        numbers.extend(pose.turn.iter().zip(more).map(|(r, w)| [r[0], r[1], r[2], w]));
        numbers.extend(self.palette.map(|c| [c[0], c[1], c[2], 0.0]));
        numbers.extend(marks);
        let over = techy::over(look.cursor, self.lumen.dims.h, &apps.waiting, |w| pose.seat(w.i), REACH).map(|w| w.source.clone());
        (pose, numbers, over)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Waiting apps' lights stay on the screen, and apart enough to point at
    #[test]
    fn waiting_apps_stay_on_the_screen_and_apart() {
        for aspect in [32.0 / 9.0, 21.0 / 9.0, 16.0 / 9.0, 4.0 / 3.0, 1.0, 9.0 / 16.0] {
            for step in 0..2000 {
                let pose = Pose::at(step as f64 * 0.73, aspect);
                let at: Vec<_> = (0..SEATS.len()).map(|i| pose.seat(i)).collect();
                for (i, a) in at.iter().enumerate() {
                    assert!(a.0 > 0.02 && a.0 < aspect - 0.02 && a.1 > 0.02 && a.1 < 0.98, "{i} at {step} on {aspect}: {a:?}");
                    for (j, b) in at[..i].iter().enumerate() {
                        assert!((a.0 - b.0).hypot(a.1 - b.1) > 0.09 * pose.size as f64, "{i} and {j} at {step} on {aspect}");
                    }
                }
            }
        }
    }
}
