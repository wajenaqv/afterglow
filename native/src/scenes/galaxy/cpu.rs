//! The galaxy's stars on the CPU: galaxy.wgsl's, worked out once instead of
//! every frame. The arms' pattern only turns, so it is drawn once into a table;
//! a star keeps its orbit and its colour, and each frame it moves on and looks
//! up how brightly the pattern shines where it is. Keep the two in step.

use std::f32::consts::{PI, TAU};

use super::{NEAR, Rgb, ROLL, STARS, TILT, WIND};
use crate::cpu::fast::{cos, exp, sin};
use crate::noise::{hash3, smooth};
use crate::scenes::lumen::{Sheet, add_up, gauss, lump};

/// The pattern's table: rows by distance from the middle, columns once round
/// along the winding (so an arm is a straight line in it)
const OUT: usize = 256;
const ROUND: usize = 2048;
const FAR: f32 = 1.2;
const CLUSTERS: usize = 150;

/// A star of the disc. In the pattern it is at `an + wind`
struct Star {
    r: f32,
    an: f32,
    wind: f32,
    speed: f32,
    z: f32,
    col: Rgb,
    light: f32,
    /// one of the few bright ones that twinkle: how fast, and from where
    twinkle: Option<(f32, f32)>,
}
/// A point of the core: its place in the bar before that turns, its colour and its light
struct Heart {
    /// how far out along the bar and across it, its angle, its height
    long: f32,
    wide: f32,
    an: f32,
    z: f32,
    r: f32,
    col: Rgb,
    light: f32,
}
/// A point of a cluster: which, how far from its middle, its colour and its light
struct Bead {
    k: usize,
    off: [f32; 3],
    col: Rgb,
    light: f32,
}

pub struct Stars {
    disc: Vec<Star>,
    core: Vec<Heart>,
    beads: Vec<Bead>,
    /// each cluster's distance and angle
    clusters: Vec<(f32, f32)>,
    /// light with the dust taken off, and how much the dust lets through
    pattern: Vec<[f32; 2]>,
    cells: Vec<Rgb>,
}

fn blend(a: Rgb, b: Rgb, k: f32) -> Rgb {
    [0, 1, 2].map(|j| a[j] + (b[j] - a[j]) * k)
}
fn winding(r: f32) -> f32 {
    WIND as f32 * (r + 0.03).ln()
}

/// galaxy.wgsl `disc`, at `w` along the winding
fn disc(r: f32, w: f32) -> [f32; 2] {
    let an = w - winding(r);
    let x = w / PI + 0.1 * (lump(r * 7.0 * an.cos() + 30.0, r * 7.0 * an.sin() + 30.0, 33.0) - 0.5);
    let x = x - x.floor();
    let comb = |fine: f32| lump(w.cos() * fine + 20.0, w.sin() * fine + 20.0, (r + 0.03).ln() * fine * 0.42 + 20.0);
    let (a, b) = (comb(5.0), comb(15.0));
    let wide = 0.55 + 0.45 * smooth(0.1, 0.5, r);
    let ridge = (-x / (0.13 * wide + 0.05)).exp() * smooth(0.0, 0.02, x) + 0.9 * (-(1.0 - x) / 0.018).exp();
    let feather = smooth(0.42, 0.78, a) * (-x / 0.42).exp();
    let light = ridge * (0.35 + 1.5 * b * b + 0.5 * a) + 0.5 * feather * (0.3 + b) + 0.035 + 0.3 * (-r / 0.07).exp();
    let d = (x - 0.9) / 0.05;
    let edge = (-d * d).exp() * (0.55 + 0.6 * b) * smooth(0.3, 0.9, 1.2 - r) * smooth(0.07, 0.2, r);
    let patch = 0.8 * smooth(0.03, 0.12, r) * smooth(0.55, 0.75, b) * (1.0 - smooth(0.05, 0.35, x));
    let through = 1.0 - 0.92 * edge.max(patch).clamp(0.0, 1.0);
    [light * through, through]
}

impl Stars {
    pub fn new(&[core_colour, warm, arm, far, knot]: &[Rgb; 5]) -> Stars {
        let pattern = (0..OUT * ROUND).map(|i| disc((i / ROUND) as f32 / (OUT - 1) as f32 * FAR, (i % ROUND) as f32 / ROUND as f32 * TAU)).collect();
        let clusters = (0..CLUSTERS as i32)
            .map(|k| {
                let r = 0.17 + 0.8 * hash3(k, 11, 0).powf(0.8);
                (r, ((k % 2) as f32 + 0.045 + 0.05 * (hash3(k, 13, 0) - 0.5)) * PI - winding(r))
            })
            .collect::<Vec<_>>();
        let (mut disc, mut core, mut beads) = (Vec::with_capacity(STARS as usize * 13 / 16 + 16), Vec::new(), Vec::new());
        for i in 0..STARS as i32 {
            let (a, b, c) = (hash3(i, 1, 0), hash3(i, 2, 0), hash3(i, 3, 0));
            match i % 16 {
                0 | 1 => {
                    let r = 0.34 * a.powf(1.25);
                    let h = 2.0 * b - 1.0;
                    let s = (1.0 - h * h).sqrt();
                    let e = (0.42 * (-r / 0.035).exp() + 0.3 * (-r / 0.095).exp()) * (0.5 + c);
                    core.push(Heart { long: 1.35 * r * s, wide: 0.72 * r * s, an: TAU * c, z: 0.42 * r * h, r, col: blend(core_colour, warm, smooth(0.02, 0.17, r)), light: e });
                }
                2 => {
                    let k = i / 16 % CLUSTERS as i32;
                    let big = hash3(k, 12, 0);
                    let wide = 0.006 + 0.012 * big * big;
                    let col = if hash3(k, 14, 0) < 0.45 { knot } else { blend(far, [1.0; 3], 0.45) };
                    let e = (0.25 + 1.3 * big * big) * (1.0 - smooth(0.7, 1.0, clusters[k as usize].0));
                    beads.push(Bead { k: k as usize, off: [wide * gauss(i, 4), wide * gauss(i, 5), 0.5 * wide * gauss(i, 6)], col, light: e });
                }
                _ => {
                    let r = 0.04 - 0.36 * (1.0 - 0.955 * a).ln();
                    let mut col = blend(arm, far, smooth(0.35, 0.85, r));
                    col = blend(col, warm, 0.9 * (1.0 - smooth(0.05, 0.34, r)));
                    col = blend(col, core_colour, 0.6 * (1.0 - smooth(0.03, 0.16, r)));
                    let twinkle = (hash3(i, 7, 0) < 0.006).then_some((0.7 + b, a * 40.0));
                    let mut mag = 0.45 + 2.2 * c * c * c * c;
                    if twinkle.is_some() {
                        (mag, col) = (7.0, blend(col, [1.0; 3], 0.6));
                    }
                    let e = 1.25 * mag * (0.2 + 0.8 * smooth(0.04, 0.3, r) + 1.1 * smooth(0.4, 0.75, r)) * (1.0 - smooth(0.85, 1.2, r));
                    disc.push(Star { r, an: TAU * b, wind: winding(r), speed: 0.05 / (0.22 + r), z: 0.014 * gauss(i, 4), col, light: e, twinkle });
                }
            }
        }
        Stars { disc, core, beads, clusters, pattern, cells: Vec::new() }
    }

    /// Every cell's light (points.rs `first`: a cell's size and the grid; `x`: galaxy.wgsl x[1..])
    pub fn light(&mut self, first: [f32; 4], x: &[[f32; 4]], marks: usize) -> &[Rgb] {
        let Stars { disc, core, beads, clusters, pattern, cells } = self;
        let [t, size, gain, flash] = x[0];
        let [cx, cy, _, turn] = x[1];
        let marks = &x[7..7 + 2 * marks];
        let view = View::new(cx, cy, size);
        let shine = gain * (1.0 + 0.9 * flash);
        // how the pattern shines at a distance and an angle (its own turning taken off)
        let at = |r: f32, w: f32| {
            let row = (r * ((OUT - 1) as f32 / FAR) + 0.5) as usize;
            // (ROUND is a power of two: its last bits are the column, whatever the turns before it)
            let col = (w * (ROUND as f32 / TAU)) as i32 as usize & (ROUND - 1);
            pattern[row.min(OUT - 1) * ROUND + col]
        };
        // a star onto the sheet, with what the marks do to it
        let put = |sheet: &mut Sheet, p: [f32; 3], r: f32, turned: Option<(f32, f32)>, mut col: Rgb, mut e: f32| {
            let (sx, sy) = view.seen(p);
            for m in marks.chunks_exact(2) {
                let (m, hue) = (m[0], m[1]);
                let (k, more) = if m[3] > 0.5 {
                    let d = m[2] - r;
                    if d < -0.05 {
                        continue;
                    }
                    (smooth(-0.05, 0.06, d) * exp(-d.max(0.0) / 0.4), 1.0)
                } else {
                    // (the core's points are on no arm)
                    let Some((an, wind)) = turned else { continue };
                    let round = (an - m[1]) * (1.0 / TAU);
                    let along = (round - (round + 0.5f32.copysign(round)) as i32 as f32) * TAU;
                    let over = (along + wind - m[0] - 0.2) / (0.2 + 0.6 * m[2]);
                    let far = (along / m[2]) * (along / m[2]) + over * over;
                    if far > 9.0 {
                        continue;
                    }
                    (exp(-far), 0.7)
                };
                let k = (k * hue[3]).min(1.0);
                col = blend(col, [hue[0], hue[1], hue[2]], (1.3 * k).min(1.0));
                e *= 1.0 + more * k;
            }
            sheet.put(sx, sy, col.map(|v| v * e * shine));
        };
        let (bar_sin, bar_cos) = (2.35 + turn).sin_cos();
        let beat: Vec<([f32; 2], f32)> = clusters.iter().enumerate().map(|(k, &(r, an))| ([r * (an + turn).cos(), r * (an + turn).sin()], 0.8 + 0.2 * (t * 0.5 + k as f32).sin())).collect();
        let (n_disc, n_core, n_beads) = (disc.len(), core.len(), beads.len());
        add_up(first, n_disc + n_core + n_beads, cells, |range, sheet| {
            let part = |from: usize, len: usize| range.start.clamp(from, from + len) - from..range.end.clamp(from, from + len) - from;
            for s in &disc[part(0, n_disc)] {
                let an = s.an + t * s.speed;
                let mut k = at(s.r, an + s.wind - turn)[0];
                if let Some((fast, from)) = s.twinkle {
                    k *= 0.6 + 0.4 * sin(t * fast + from);
                }
                put(sheet, [s.r * cos(an), s.r * sin(an), s.z], s.r, Some((an, s.wind)), s.col, s.light * k);
            }
            for h in &core[part(n_disc, n_core)] {
                let an = h.an + t * 0.12;
                let (px, py) = (h.long * cos(an), h.wide * sin(an));
                let (px, py) = (px * bar_cos - py * bar_sin, px * bar_sin + py * bar_cos);
                let mut k = 1.0;
                if h.z < 0.0 {
                    let qy = py - h.z * view.lean;
                    let r = (px * px + qy * qy).sqrt();
                    k = 0.85 * (0.3 + 0.7 * at(r, qy.atan2(px) - turn + winding(r))[1]);
                }
                put(sheet, [px, py, h.z], h.r, None, h.col, h.light * k);
            }
            for b in &beads[part(n_disc + n_core, n_beads)] {
                let ([px, py], k) = beat[b.k];
                put(sheet, [px + b.off[0], py + b.off[1], b.off[2]], clusters[b.k].0, Some((clusters[b.k].1 + turn, winding(clusters[b.k].0))), b.col, b.light * k);
            }
        })
    }
}

/// galaxy.wgsl `seen`: from the galaxy's plane to the screen
struct View {
    cx: f32,
    cy: f32,
    size: f32,
    tilt: (f32, f32),
    roll: (f32, f32),
    /// tan of the tilt
    lean: f32,
}
impl View {
    fn new(cx: f32, cy: f32, size: f32) -> View {
        View { cx, cy, size, tilt: (TILT as f32).sin_cos(), roll: (ROLL as f32).sin_cos(), lean: (TILT as f32).tan() }
    }
    #[inline(always)]
    fn seen(&self, [x, y, z]: [f32; 3]) -> (f32, f32) {
        let k = self.size * (1.0 + NEAR as f32 * (y * self.tilt.0 + z * self.tilt.1));
        let y = y * self.tilt.1 - z * self.tilt.0;
        (self.cx + k * (x * self.roll.1 - y * self.roll.0), self.cy + k * (x * self.roll.0 + y * self.roll.1))
    }
}
