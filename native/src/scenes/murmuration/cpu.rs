//! The murmuration on the CPU: murmuration.wgsl's birds, eight side by side,
//! and murmuration_sky.wgsl's passes over their light. Keep them in step.

use super::{BIRDS, FINER, Numbers, SUN_X};
use crate::cpu::fast::{cos, exp, sin};
use crate::cpu::glyphs::{CellMasks, level_u8};
use crate::cpu::{Frame, in_bands};
use crate::gpu::{Dims, FONT_BOLD, INK, atlas_pixels};
use crate::noise::{hash3, smooth};
use crate::scenes::points::{Block, COVER, GLYPHS, LANES, light_on_cpu};

type Lanes = [f32; LANES];
type Lanes3 = [Lanes; 3];

/// murmuration.wgsl `shape`, with what depends only on the clock worked out once
struct Waves {
    t: f32,
    /// where the waist is, how deep, and the flock's length
    waist: f32,
    deep: f32,
    long: f32,
    a: (f32, f32),
    b: (f32, f32),
}
impl Waves {
    fn at(t: f32) -> Waves {
        let (a, b) = (0.75 * (t * 0.053).sin(), -0.18 + 0.32 * (t * 0.041 + 2.0).sin());
        Waves { t, waist: 0.45 * (t * 0.061 + 1.0).sin(), deep: 0.62 * (0.5 + 0.5 * (t * 0.083).sin()), long: 0.43 + 0.06 * (t * 0.09).sin(), a: (a.sin(), a.cos()), b: (b.sin(), b.cos()) }
    }
    #[inline(always)]
    fn shape(&self, q: &Lanes3) -> Lanes3 {
        let t = self.t;
        let mut out = [[0.0; LANES]; 3];
        for l in 0..LANES {
            let n = (q[0][l] - self.waist) / 0.34;
            let pinch = 1.0 - self.deep * exp(-n * n);
            let (mut x, mut y, mut z) = (q[0][l] * self.long, q[1][l] * 0.19 * pinch, q[2][l] * 0.24 * pinch);
            y += 0.12 * sin(x * 6.0 - t * 0.23);
            x += 0.07 * sin(y * 9.0 + t * 0.17 + 1.0);
            z += 0.13 * sin(x * 6.5 + t * 0.19);
            y += 0.055 * sin(z * 13.0 + x * 7.0 - t * 0.31);
            x += 0.045 * sin(z * 11.0 - t * 0.27);
            let (x, z) = (x * self.a.1 + z * self.a.0, z * self.a.1 - x * self.a.0);
            out[0][l] = x * self.b.1 - y * self.b.0;
            out[1][l] = x * self.b.0 + y * self.b.1;
            out[2][l] = z;
        }
        out
    }
    /// How the shape changes along one side of the ball (`side` 0, 1, 2)
    #[inline(always)]
    fn along(&self, q: &Lanes3, side: usize) -> Lanes3 {
        let (mut p, mut m) = (*q, *q);
        for l in 0..LANES {
            p[side][l] += 0.01;
            m[side][l] -= 0.01;
        }
        let (mut p, m) = (self.shape(&p), self.shape(&m));
        for k in 0..3 {
            for l in 0..LANES {
                p[k][l] -= m[k][l];
            }
        }
        p
    }
}

#[inline(always)]
fn ease(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
#[inline(always)]
fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// murmuration.wgsl `vs_point` for eight birds
fn birds(first: u32, x: &[[f32; 4]], out: &mut Block) {
    let [t, size, gain, flash] = x[1];
    let [cx, cy, marks, _] = x[2];
    let waves = Waves::at(t);
    let id = |l: usize| first as i32 + l as i32;
    let (mut q, mut r) = ([[0.0; LANES]; 3], [0.0f32; LANES]);
    for l in 0..LANES {
        let i = id(l);
        r[l] = hash3(i, 1, 0).powf(0.36);
        if i % 40 == 0 {
            r[l] *= 1.0 + 0.45 * hash3(i, 4, 0);
        }
        let h = hash3(i, 2, 0) * 2.0 - 1.0;
        let an = hash3(i, 3, 0) * std::f32::consts::TAU + t * (0.1 + 0.05 * hash3(i, 5, 0));
        let s = (1.0 - h * h).sqrt();
        (q[0][l], q[1][l], q[2][l]) = (r[l] * s * cos(an), r[l] * s * sin(an), r[l] * h);
    }
    let p = waves.shape(&q);
    let (dx, dy, dz) = (waves.along(&q, 0), waves.along(&q, 1), waves.along(&q, 2));
    let to = x[3];
    let mut e = [0.0f32; LANES];
    let mut c = [[0.0f32; LANES]; 3];
    for l in 0..LANES {
        let i = id(l);
        let own = hash3(i, 8, 0) * std::f32::consts::TAU;
        let near = size / (1.0 + 0.55 * p[2][l]);
        out.x[l] = cx + (p[0][l] + 0.0035 * sin(t * 0.9 + own)) * near;
        out.y[l] = cy + (p[1][l] + 0.0035 * cos(t * 0.8 + own * 1.7)) * near;
        // the sun's direction back in the ball, and how much of the flock is on that side
        let cross = |a: &Lanes3, b: &Lanes3| [a[1][l] * b[2][l] - a[2][l] * b[1][l], a[2][l] * b[0][l] - a[0][l] * b[2][l], a[0][l] * b[1][l] - a[1][l] * b[0][l]];
        let (u, v, w) = (cross(&dy, &dz), cross(&dz, &dx), cross(&dx, &dy));
        let dot = |a: [f32; 3]| a[0] * to[0] + a[1] * to[1] + a[2] * to[2];
        let side = if dx[0][l] * u[0] + dx[1][l] * u[1] + dx[2][l] * u[2] >= 0.0 { 1.0 } else { -1.0 };
        let s = [dot(u) * side, dot(v) * side, dot(w) * side];
        let far = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt().max(1e-20);
        let (qx, qy, qz) = (q[0][l], q[1][l], q[2][l]);
        let b = (qx * s[0] + qy * s[1] + qz * s[2]) / far;
        let deep = (b * b + 1.0 - (r[l] * r[l]).min(1.0)).max(0.0).sqrt() - b;
        // thin edges, seen side on, let the light through
        let n = [0, 1, 2].map(|k| qx * u[k] + qy * v[k] + qz * w[k]);
        let nz = n[2].abs() / (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-20);
        let edge = ease(0.55, 1.0, r[l]) * (1.0 - nz) * (1.0 - nz);
        let sun = (exp(-1.9 * deep) * (1.0 + 0.9 * edge)).min(1.0);
        // the banking wave
        let wave = 0.5 + 0.5 * sin(qx * 6.5 + 1.8 * qy + 1.2 * sin(qz * 2.0 + t * 0.1) - t * 0.9);
        let bank = 0.55 + 0.75 * wave * wave * wave;
        let (lit, hot) = (ease(0.04, 0.5, sun), ease(0.55, 1.0, sun) * (0.45 + 0.55 * wave));
        for k in 0..3 {
            c[k][l] = mix(mix(x[4][k], x[5][k], lit), x[6][k], hot);
        }
        e[l] = (0.3 + 0.35 * edge + 2.9 * sun * bank) * (0.5 + hash3(i, 6, 0)) * (1.0 - 0.6 * p[2][l]) * if r[l] > 1.0 { 0.45 } else { 1.0 };
    }
    // the marks: messages' ripples and waiting apps' knots
    let (mut dim, mut held) = ([1.0f32; LANES], [0.0f32; LANES]);
    for n in 0..marks as usize {
        let (m, hue) = (x[7 + 2 * n], x[8 + 2 * n]);
        for l in 0..LANES {
            let (paint, light, strength);
            if m[3] < 0.5 {
                let (ex, ey) = (out.x[l] - m[0], out.y[l] - m[1]);
                let d2 = (ex * ex + ey * ey) / (m[2] * m[2] * size * size);
                strength = (ease(-0.12, 0.12, exp(-d2) - 0.06 - 0.94 * hash3(id(l), 7, 0)) * hue[3]).min(1.0);
                (paint, light) = (strength, 1.35 + 0.42 * e[l].min(2.6));
                dim[l] *= 1.0 - 0.72 * hue[3].min(1.0) * exp(-d2 / 4.5);
                held[l] = held[l].max(strength);
            } else {
                let (a, b, z) = (q[0][l] - m[0], (q[1][l] - m[1]) * 0.62, q[2][l] * 0.62);
                let front = m[2] - (a * a + b * b + z * z).sqrt();
                strength = ((ease(0.0, 0.16, front) * exp(-front.max(0.0) / 0.85) + 0.7 * exp(-front * front / 0.01)) * hue[3]).min(1.0);
                (paint, light) = ((1.6 * strength).min(1.0), 2.4);
            }
            for k in 0..3 {
                c[k][l] = mix(c[k][l], hue[k], paint);
            }
            e[l] = mix(e[l], light, 0.9 * strength);
        }
    }
    for l in 0..LANES {
        let k = e[l] * mix(dim[l], 1.0, held[l]) * gain * (1.0 + 1.1 * flash);
        (out.r[l], out.g[l], out.b[l]) = (c[0][l] * k, c[1][l] * k, c[2][l] * k);
    }
}

/// The treetops at x (murmuration_sky.wgsl `trees`)
fn trees(x: f32) -> f32 {
    let bump = |x: f32| {
        let (i, f) = (x.floor() as i32, x - x.floor());
        mix(hash3(i, 3, 1), hash3(i + 1, 3, 1), f * f * (3.0 - 2.0 * f))
    };
    0.975 - 0.04 * bump(x * 2.3) - 0.022 * bump(x * 13.0) - 0.012 * bump(x * 61.0)
}

/// The sky's blur as weights for whole cells: its 17 samples, `step` cells
/// apart, each read between the two cells it falls between
fn weights(step: f32) -> Vec<f32> {
    let half = (8.0 * step).floor() as usize + 1;
    let mut w = vec![0.0f32; 2 * half + 1];
    let all: f32 = (-8..=8).map(|i| (-((i * i) as f32) / 22.0).exp()).sum();
    for i in -8i32..=8 {
        let (g, at) = ((-((i * i) as f32) / 22.0).exp() / all, step * i as f32);
        let k = at - at.floor();
        let j = (at.floor() as i32 + half as i32) as usize;
        w[j] += g * (1.0 - k);
        if k > 0.0 {
            w[j + 1] += g * k;
        }
    }
    w
}

/// Blurred across, then down
fn blurred(src: &[[f32; 3]], cols: usize, across: &[f32], down: &[f32]) -> Vec<[f32; 3]> {
    let rows = src.len() / cols;
    let mut one = vec![[0.0f32; 3]; src.len()];
    let half = across.len() / 2;
    in_bands(&mut one, cols, |r0, band| {
        for (i, line) in band.chunks_mut(cols).enumerate() {
            let from = &src[(r0 + i) * cols..(r0 + i + 1) * cols];
            for (c, o) in line.iter_mut().enumerate() {
                // (cells off the picture are dark)
                let start = c.saturating_sub(half);
                for (v, w) in from[start..(c + half + 1).min(cols)].iter().zip(&across[start + half - c..]) {
                    for k in 0..3 {
                        o[k] += v[k] * w;
                    }
                }
            }
        }
    });
    let mut two = vec![[0.0f32; 3]; src.len()];
    let half = down.len() / 2;
    in_bands(&mut two, cols, |r0, band| {
        for (i, line) in band.chunks_mut(cols).enumerate() {
            let r = r0 + i;
            for y in r.saturating_sub(half)..(r + half + 1).min(rows) {
                let w = down[y + half - r];
                for (o, v) in line.iter_mut().zip(&one[y * cols..(y + 1) * cols]) {
                    for k in 0..3 {
                        o[k] += v[k] * w;
                    }
                }
            }
        }
    });
    two
}

/// Where the middle of texel `i` of a picture `fine` times finer falls between
/// two of `n` cells (a linear sampler, held at the edges)
fn split(i: usize, fine: usize, n: usize) -> (usize, usize, f32) {
    let v = ((i as f32 + 0.5) / fine as f32 - 0.5).clamp(0.0, (n - 1) as f32);
    (v as usize, (v as usize + 1).min(n - 1), v.fract())
}

/// How the sky's three glows fall off at one place, and how much the trees leave of it
#[derive(Clone, Copy, Default)]
struct Sky {
    dusk: f32,
    high: f32,
    open: f32,
}

/// Full light in the whole-number maths of `draw`: a byte (255) times 256
const ONE: f32 = 255.0 * 256.0;

pub struct Picture {
    dims: Dims,
    masks: CellMasks,
    cells: Vec<[f32; 3]>,
    /// for each texel of the air (the sky doesn't move)
    sky: Vec<Sky>,
    /// for each cell: the dusk's own light in the characters; None behind the trees
    low: Vec<Option<f32>>,
    /// half a step of noise either way, NOISE pixels square, laid over the screen like tiles
    noise: Vec<i32>,
}
const NOISE: usize = 256;

impl Picture {
    pub fn new(d: Dims) -> Picture {
        let (w, h) = ((d.cw * d.dpr).round().max(1.0) as usize, (d.ch * d.dpr).round().max(1.0) as usize);
        let masks = CellMasks::new(&atlas_pixels(&d, GLYPHS, FONT_BOLD), GLYPHS.chars().count(), w, h, *INK, true, false);
        let (cols, rows) = (d.cols as usize, d.rows as usize);
        let fine = FINER as usize;
        let place = |c: f32, r: f32| (c * d.cw / d.h, r * d.ch / d.h);
        let from_sun = |x: f32| x * d.h / d.w - SUN_X as f32;
        let mut sky = vec![Sky::default(); cols * rows * fine * fine];
        for (i, s) in sky.iter_mut().enumerate() {
            let (c, r) = (i % (cols * fine), i / (cols * fine));
            let (px, py) = place((c as f32 + 0.5) / fine as f32, (r as f32 + 0.5) / fine as f32);
            let (x, up) = (from_sun(px), (0.965 - py).max(0.0));
            *s = Sky {
                dusk: 0.75 * (-up / 0.03 - x * x / 0.03).exp() + 0.32 * (-up / 0.085 - x * x / 0.13).exp(),
                high: 0.17 * (-up / 0.2 - x * x / 0.3).exp(),
                open: 1.0 - smooth(-0.004, 0.004, py - trees(px)),
            };
        }
        let low = (0..cols * rows)
            .map(|i| {
                let (px, py) = place((i % cols) as f32 + 0.5, (i / cols) as f32 + 0.5);
                let x = from_sun(px);
                (py <= trees(px)).then(|| 0.4 * (-(0.965 - py) / 0.04 - x * x / 0.09).exp())
            })
            .collect();
        let noise = (0..NOISE * NOISE).map(|i| ((hash3((i % NOISE) as i32, (i / NOISE) as i32, 9) - 0.5) * 256.0) as i32).collect();
        Picture { dims: d, masks, cells: Vec::new(), sky, low, noise }
    }

    pub fn draw(&mut self, frame: &mut Frame, n: Numbers) {
        let (cols, rows) = (self.dims.cols as usize, self.dims.rows as usize);
        light_on_cpu(birds, &mut self.cells, n.first, &[(BIRDS, n.birds)]);
        let light = &self.cells[..cols * rows];
        let air = self.air(light, &n.sky, n.flash);
        let ink = self.characters(light, n.sky[0]);
        self.pixels(frame, &air, &ink);
    }

    /// The light in the air (`fs_air`), in 1/65280ths
    fn air(&self, light: &[[f32; 3]], sky: &[[f32; 4]; 3], flash: f32) -> Vec<[i32; 3]> {
        let (cols, rows, fine) = (self.dims.cols as usize, self.dims.rows as usize, FINER as usize);
        let [dusk, high, steps] = sky;
        let near = blurred(light, cols, &weights(steps[0]), &weights(steps[1]));
        let wide = blurred(&near, cols, &weights(steps[2]), &weights(steps[3]));
        let glow: Vec<[f32; 3]> = near.iter().zip(&wide).map(|(a, b)| [0, 1, 2].map(|k| dusk[3] * (0.2 * a[k] + 0.3 * b[k]))).collect();
        let across: Vec<_> = (0..cols * fine).map(|c| split(c, fine, cols)).collect();
        let flare = 1.0 + 0.5 * flash;
        let mut air = vec![[0i32; 3]; self.sky.len()];
        in_bands(&mut air, cols * fine, |r0, band| {
            let mut row = vec![[0.0f32; 3]; cols];
            for (i, line) in band.chunks_mut(cols * fine).enumerate() {
                let r = r0 + i;
                // the glow between two rows of cells, then between two of its cells
                let (a, b, k) = split(r, fine, rows);
                for ((o, a), b) in row.iter_mut().zip(&glow[a * cols..(a + 1) * cols]).zip(&glow[b * cols..(b + 1) * cols]) {
                    *o = [mix(a[0], b[0], k), mix(a[1], b[1], k), mix(a[2], b[2], k)];
                }
                for ((o, s), &(a, b, k)) in line.iter_mut().zip(&self.sky[r * cols * fine..]).zip(&across) {
                    let (a, b) = (row[a], row[b]);
                    for j in 0..3 {
                        let v = (mix(a[j], b[j], k) + (dusk[j] * s.dusk + high[j] * s.high) * flare) * s.open;
                        o[j] = ((1.0 - exp(-v)) * ONE) as i32;
                    }
                }
            }
        });
        air
    }

    /// Each cell's character (0 none, else its slot + 1) and colour (`sampleCell`)
    fn characters(&self, light: &[[f32; 3]], dusk: [f32; 4]) -> Vec<[u8; 4]> {
        let (cols, rows) = (self.dims.cols as usize, self.dims.rows as usize);
        let mut out = vec![[0u8; 4]; cols * rows];
        for (i, o) in out.iter_mut().enumerate() {
            let Some(low) = self.low[i] else { continue };
            let (c, r) = (i % cols, i / cols);
            let mut s = [0, 1, 2].map(|k| dusk[k] * low);
            for y in r.saturating_sub(1)..(r + 2).min(rows) {
                for x in c.saturating_sub(1)..(c + 2).min(cols) {
                    let w = if x == c { 0.84 } else { 0.08 } * if y == r { 0.84 } else { 0.08 };
                    for k in 0..3 {
                        s[k] += light[y * cols + x][k] * w;
                    }
                }
            }
            let top = s[0].max(s[1]).max(s[2]);
            if top <= 1e-6 {
                continue;
            }
            let full = 1.0 - (-top * 0.95).exp();
            let tone = 0.44 * full.powf(1.15);
            let (mut g, mut lift) = (0, 0.85);
            if tone < 0.05 {
                if hash3(c as i32, r as i32, 5) >= (tone / 0.05).powf(1.1) {
                    continue;
                }
            } else {
                while g < 10 && COVER[g] < tone * 1.2 {
                    g += 1;
                }
                lift = (1.15 * tone / COVER[g]).clamp(0.6, 1.0);
            }
            let white = 0.14 * smooth(0.75, 1.0, full);
            let q = s.map(|v| ((mix(v / top, 1.0, white) * lift).clamp(0.0, 1.0) * 63.0 + 0.5).floor() as u8 * 4);
            *o = [q[0], q[1], q[2], g as u8 + 1];
        }
        out
    }

    /// The air blended smoothly over the screen, the characters over it (`fs_picture`)
    fn pixels(&self, frame: &mut Frame, air: &[[i32; 3]], ink: &[[u8; 4]]) {
        let d = &self.dims;
        let (w, fine) = (frame.w, FINER as usize);
        let (cols, rows) = (d.cols as usize, d.rows as usize);
        let (ac, ar) = (cols * fine, rows * fine);
        // where a pixel falls between two texels, across or down
        let split = |p: usize, cell: f32, last: usize| {
            let v = ((p as f32 + 0.5) / d.dpr / cell * fine as f32 - 0.5).clamp(0.0, last as f32);
            (v as usize, (v as usize + 1).min(last), (v.fract() * 256.0) as i32)
        };
        let across: Vec<_> = (0..w).map(|x| split(x, d.cw, ac - 1)).collect();
        let (cw, ch) = (self.masks.w, self.masks.h);
        in_bands(&mut frame.px, w, |y0, band| {
            let (mut row, mut line) = (vec![[0i32; 3]; ac], vec![[0i32; 3]; w]);
            for (i, out) in band.chunks_mut(w).enumerate() {
                let y = y0 + i;
                let (r0, r1, k) = split(y, d.ch, ar - 1);
                for ((o, a), b) in row.iter_mut().zip(&air[r0 * ac..(r0 + 1) * ac]).zip(&air[r1 * ac..(r1 + 1) * ac]) {
                    *o = [0, 1, 2].map(|j| a[j] + (((b[j] - a[j]) * k) >> 8));
                }
                // the noise: without it so faint a slope shows as bands
                let grain = &self.noise[(y % NOISE) * NOISE..(y % NOISE + 1) * NOISE];
                for ((o, &(c0, c1, k)), noise) in line.iter_mut().zip(&across).zip(grain.iter().cycle()) {
                    let (a, b) = (row[c0], row[c1]);
                    *o = [0, 1, 2].map(|j| (a[j] + (((b[j] - a[j]) * k) >> 8) + noise).max(0));
                }
                let (r, ly) = (y / ch, y % ch);
                if r < rows {
                    for (c, &[q0, q1, q2, slot]) in ink[r * cols..(r + 1) * cols].iter().enumerate() {
                        if slot == 0 {
                            continue;
                        }
                        let mask = &self.masks.get(slot as usize - 1, level_u8(q0, q1, q2))[ly * cw..(ly + 1) * cw];
                        for (o, &m) in line.iter_mut().skip(c * cw).zip(mask) {
                            for (v, q) in o.iter_mut().zip([q0, q1, q2]) {
                                // colour x coverage in 1/65025ths, a little less over a bright air
                                let add = q as i32 * m as i32;
                                *v += add - (((add >> 8) * (*v >> 8)) >> 1);
                            }
                        }
                    }
                }
                for (o, p) in out.iter_mut().zip(&line) {
                    let b = |v: i32| ((v + 128) >> 8).clamp(0, 255) as u32;
                    *o = b(p[0]) << 16 | b(p[1]) << 8 | b(p[2]);
                }
            }
        });
    }
}
