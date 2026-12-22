//! The star's points on the CPU: star.wgsl's, with fewer to work out. The points
//! spread over the screen never move, so away from the thin bright edge all of a
//! cell's points become one in its middle, as strong as they are together. Keep
//! the two in step.

use std::f32::consts::{PI, TAU};

use super::{ARCADE, FACE, Place, ROLL, Rgb};
use crate::cpu::fast::{exp, sin};
use crate::noise::hash3;
use crate::scenes::lumen::{Sheet, add_up, gauss, lump};

/// How near the edge every point counts on its own (star radii)
const THIN: f32 = 0.035;
/// Past this no ray reaches
const FAR: f32 = 0.5;

/// A place that burns: its spot on the screen, where that is round the star, and its share of the light
#[derive(Clone, Copy)]
struct Spot {
    at: [f32; 2],
    p: [f32; 2],
    r: f32,
    an: f32,
    weight: f32,
}
/// A point of an arcade, the same in each: its place along its arch (0..1), which
/// arch, and what follows from them
struct Bead {
    s: f32,
    row: usize,
    up: f32,
    lift: f32,
    across: f32,
    feet: f32,
    off: [f32; 2],
}

pub struct Burning {
    spots: Vec<Spot>,
    beads: Vec<Bead>,
    cells: Vec<Rgb>,
}

#[inline(always)]
fn blend(a: Rgb, b: Rgb, k: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k]
}
#[inline(always)]
fn ease(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn rgb(v: [f32; 4]) -> Rgb {
    [v[0], v[1], v[2]]
}

/// star.wgsl `threads`
fn threads(at: [f32; 3], t: f32) -> f32 {
    let [x, y, z] = at.map(|v| v * 6.0);
    let p = [at[0] + 0.1 * lump(x, y, z + 0.06 * t), at[1] + 0.1 * lump(x + 7.0, y + 0.05 * t, z), at[2] + 0.1 * lump(x + 0.04 * t, y + 13.0, z)];
    let a = 1.0 - (2.0 * lump(p[0] * 13.0, p[1] * 13.0 + 0.05 * t, p[2] * 13.0 + 3.0) - 1.0).abs();
    let b = 1.0 - (2.0 * lump(p[0] * 31.0 - 0.08 * t, p[1] * 31.0, p[2] * 31.0 - 5.0) - 1.0).abs();
    a * a * a * a * (0.4 + 0.9 * b * b)
}

impl Burning {
    pub fn new([cw, ch, cols, rows]: [f32; 4], place: Place) -> Burning {
        let (cx, cy, size) = (place.cx as f32, place.cy as f32, place.size as f32);
        let spot = |x: f32, y: f32, weight: f32| {
            let p = [(x - cx) / size, (y - cy) / size];
            Spot { at: [x, y], p, r: p[0].hypot(p[1]), an: p[1].atan2(p[0]), weight }
        };
        let mut whole = vec![0.0f32; (cols * rows) as usize];
        let mut spots = Vec::new();
        for i in 0..FACE as i32 {
            let s = spot(hash3(i, 1, 0) * place.aspect as f32, hash3(i, 2, 0), 0.55 + 0.9 * hash3(i, 3, 0));
            if (s.r - 1.0).abs() < THIN {
                spots.push(s);
            } else if s.r < 1.0 + FAR {
                whole[(s.at[1] / ch) as usize * cols as usize + (s.at[0] / cw) as usize] += s.weight;
            }
        }
        for (i, &w) in whole.iter().enumerate().filter(|(_, w)| **w > 0.0) {
            spots.push(spot(((i % cols as usize) as f32 + 0.5) * cw, ((i / cols as usize) as f32 + 0.5) * ch, w));
        }
        // mixed up, so each thread gets as much of the dear part (the face) as the others
        let mut order: Vec<usize> = (0..spots.len()).collect();
        order.sort_by(|a, b| hash3(*a as i32, 9, 9).total_cmp(&hash3(*b as i32, 9, 9)));
        let spots = order.into_iter().map(|i| spots[i]).collect();
        let beads = (0..ARCADE as i32)
            .map(|i| {
                let s = hash3(i, 1, 0);
                let up = (PI * s).sin().max(0.0);
                Bead { s, row: ((hash3(i, 2, 0) * 7.0) as usize).min(6), up, lift: up.powf(0.8), across: (PI * s).cos(), feet: (-s.min(1.0 - s) / 0.1).exp(), off: [0.0007 * gauss(i, 4), 0.0007 * gauss(i, 6)] }
            })
            .collect();
        Burning { spots, beads, cells: Vec::new() }
    }

    /// Every cell's light (points.rs `first`: a cell's size and the grid; `x`: star.wgsl x[1..])
    pub fn light(&mut self, first: [f32; 4], x: &[[f32; 4]], arcades: usize) -> &[Rgb] {
        let Burning { spots, beads, cells } = self;
        let ([t, size, gain, flash], [cx, cy, ..]) = (x[0], x[1]);
        let colours = [rgb(x[2]), rgb(x[3]), rgb(x[4])];
        let marks: Vec<([f32; 4], [f32; 4])> = x[5..5 + 2 * arcades].chunks_exact(2).map(|m| (m[0], m[1])).collect();
        let shine = 1.0 + 0.8 * flash;
        let roll = t * ROLL as f32;
        let turn = roll.sin_cos();
        // how unevenly the edge burns, once round
        const ROUND: usize = 1024;
        let uneven: Vec<f32> = (0..=ROUND)
            .map(|i| {
                let a = i as f32 / ROUND as f32 * TAU - PI - roll;
                lump(5.0 * a.cos() + 40.0, 5.0 * a.sin() + 40.0, 0.02 * t + 40.0)
            })
            .collect();
        let uneven_at = |an: f32| {
            let v = ((an + PI) * (ROUND as f32 / TAU)).clamp(0.0, ROUND as f32 - 0.01);
            let (i, k) = (v as usize, v.fract());
            uneven[i] + (uneven[i + 1] - uneven[i]) * k
        };
        let arches: Vec<[Arch; 7]> = marks.iter().map(|(m, hue)| Arch::seven(*m, hue[3])).collect();
        add_up(first, spots.len() + arcades * beads.len(), cells, |range, sheet| {
            let part = |from: usize, len: usize| range.start.clamp(from, from + len) - from..range.end.clamp(from, from + len) - from;
            for s in &spots[part(0, spots.len())] {
                let Some((mut e, near, mut c)) = burn(s, t, roll, turn, uneven_at(s.an), &colours) else { continue };
                for (m, hue) in marks.iter().filter(|(m, _)| m[3] >= 0.0) {
                    let d = (s.an - m[0]) / (0.6 * m[1] + m[3]);
                    if d * d > 9.0 {
                        continue;
                    }
                    // as the arcade settles its colour reaches further, into the rays and the face
                    let settled = 1.0 - (m[2] / 0.05).min(1.0);
                    let wide = near + (exp(-(s.r - 1.0).abs() / 0.07) - near) * settled;
                    let k = (wide * exp(-d * d) * hue[3]).min(1.0);
                    c = blend(c, rgb(*hue), (0.85 + 0.1 * settled) * k);
                    e *= 1.0 + (0.5 + 0.7 * settled) * k;
                }
                let e = e * s.weight * gain * shine;
                sheet.put(s.at[0], s.at[1], c.map(|v| v * e));
            }
            for (n, (_, hue)) in marks.iter().enumerate().filter(|(_, (m, _))| m[2] >= 0.0005) {
                for b in &beads[part(spots.len() + n * beads.len(), beads.len())] {
                    arches[n][b.row].put(sheet, b, *hue, t, colours[2], [cx, cy, size, shine]);
                }
            }
        })
    }
}

/// How brightly the star burns at a spot, how near the edge that is, and its colour (star.wgsl `vs_point`)
#[inline(always)]
fn burn(s: &Spot, t: f32, roll: f32, (sin_roll, cos_roll): (f32, f32), uneven: f32, [deep, edge_colour, hot]: &[Rgb; 3]) -> Option<(f32, f32, Rgb)> {
    let h = s.r - 1.0;
    let (e, near, c);
    if h < 0.0 {
        let (edge, rim, fade) = (exp(h / 0.0055), exp(h / 0.035), exp(h / 0.16));
        let on = [s.p[0] * cos_roll + s.p[1] * sin_roll, s.p[1] * cos_roll - s.p[0] * sin_roll, (1.0 - s.r * s.r).max(0.0).sqrt()];
        let live = ease(0.45, 0.72, lump(on[0] * 4.5 + 20.0, on[1] * 4.5 + 20.0, on[2] * 4.5 + 20.0));
        let g = threads(on, t);
        near = edge.max(0.8 * rim);
        e = edge * (0.7 + 1.3 * uneven) + rim * (0.18 + 0.4 * uneven + 0.9 * g) + fade * (0.05 + 1.5 * g * (0.25 + live) + 0.12 * live);
        let warm = blend(*deep, *edge_colour, (1.1 * rim + 1.3 * g * (0.3 + live) * fade).clamp(0.0, 1.0));
        c = blend(warm, *hot, (0.85 * edge + 0.9 * g * live * fade).clamp(0.0, 0.9));
    } else {
        let ray = lump((s.an - roll) * 26.0 + 60.0, 63.0, 0.03 * t + 60.0);
        let far = exp(-h / (0.012 + 0.075 * ray * ray * (0.4 + uneven)));
        let edge = 0.95 * exp(-h / 0.0055) * (0.5 + uneven);
        if edge + 0.62 * 1.4 * far < 0.01 {
            return None;
        }
        let fine = lump((s.an - roll) * 95.0 + 60.0, h * 9.0 - t * 0.12 + 60.0, 69.0);
        near = exp(-h / 0.03);
        e = edge + 0.62 * far * (0.3 + 1.1 * fine * fine);
        c = blend(*hot, blend(*edge_colour, *deep, ease(0.01, 0.11, h)), ease(0.0, 0.012, h));
    }
    (e >= 0.01).then_some((e, near, c))
}

/// One arch of an arcade: what is the same all along it (star.wgsl `arcade`)
#[derive(Clone, Copy, Default)]
struct Arch {
    dir: [f32; 2],
    deep: f32,
    high: f32,
    /// sideways: the arch's own place, half its width, its lean
    side: f32,
    wide: f32,
    lean: f32,
    q: f32,
    /// how much the light running along it whitens it
    hot: f32,
    /// its strength: a low arcade is a faint one
    light: f32,
}
impl Arch {
    fn seven(m: [f32; 4], strength: f32) -> [Arch; 7] {
        let own = m[3] < 0.0;
        let which = if own { -m[3] as i32 } else { (m[0].abs() * 97.0) as i32 };
        let lean = if hash3(which, 5, 3) > 0.5 { 1.0 } else { -1.0 };
        let mut arches = [Arch::default(); 7];
        for (row, a) in arches.iter_mut().enumerate() {
            let (j, q) = (row as f32 / 6.0, hash3(row as i32, which, 3));
            *a = Arch {
                dir: [m[0].cos(), m[0].sin()],
                deep: -0.08 + 0.42 * j,
                high: m[2] * (0.62 + 0.38 * (PI * (0.15 + 0.8 * j)).sin() + 0.16 * (q - 0.5)),
                side: lean * m[1] * 1.25 * (j - 0.5),
                wide: m[1] * (0.85 + 0.3 * q),
                lean: lean * 0.12 * m[2],
                q,
                hot: if own { 0.6 } else { 0.25 },
                light: strength * if own { 1.0 } else { (m[2] / 0.05).min(1.0) },
            };
        }
        arches
    }
    #[inline(always)]
    fn put(&self, sheet: &mut Sheet, b: &Bead, hue: [f32; 4], t: f32, hot: Rgb, [cx, cy, size, shine]: [f32; 4]) {
        let sway = 0.004 * sin(t * 0.3 + b.row as f32 * 1.5);
        let side = self.side - self.wide * b.across + (self.lean * b.up + sway) * b.up;
        let r = (1.0 - self.deep * self.deep - side * side).max(0.0).sqrt() + self.high * b.lift;
        let [dx, dy] = self.dir;
        let (px, py) = (dx * r - dy * side + b.off[0], dy * r + dx * side + b.off[1]);
        if self.deep < 0.0 && px * px + py * py < 1.0 {
            return;
        }
        let wave = 0.5 + 0.5 * sin(b.s * 8.0 - t * 0.8 + self.q * 40.0);
        let run = wave * wave * wave;
        let colour = rgb(hue);
        let c = blend(colour, blend(colour, hot, 0.75), (0.8 * b.feet + self.hot * run).clamp(0.0, 1.0));
        let e = self.light * (0.35 + 0.9 * run + 0.9 * b.feet) * (0.5 + 0.8 * self.q) * 0.15 * shine;
        sheet.put(cx + size * px, cy + size * py, c.map(|v| v * e));
    }
}
