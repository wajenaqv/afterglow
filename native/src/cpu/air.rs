//! Soft light in the air behind characters, on the CPU: a blur of the cells'
//! light and the picture made of the two (the murmuration's sky, and the glow
//! round things that make their own light, scenes/lumen.rs).

use super::glyphs::{CellMasks, level_u8};
use super::{Frame, in_bands};
use crate::gpu::{Dims, FONT_BOLD, INK, atlas_pixels};
use crate::noise::hash3;

/// The shaders' blur as weights for whole cells: its 17 samples, `step` cells
/// apart, each read between the two cells it falls between
pub fn weights(step: f32) -> Vec<f32> {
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
pub fn blurred(src: &[[f32; 3]], cols: usize, across: &[f32], down: &[f32]) -> Vec<[f32; 3]> {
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

/// Full light in the whole-number maths of `Over`: a byte (255) times 256
pub const ONE: f32 = 255.0 * 256.0;

/// Characters laid over the light in the air
pub struct Over {
    dims: Dims,
    masks: CellMasks,
    /// the air's texels to a cell, across and down
    fine: usize,
    /// half a step of noise either way, NOISE pixels square, laid over the screen like tiles
    noise: Vec<i32>,
}
const NOISE: usize = 256;

impl Over {
    pub fn new(d: Dims, glyphs: &str, fine: usize) -> Over {
        let (w, h) = ((d.cw * d.dpr).round().max(1.0) as usize, (d.ch * d.dpr).round().max(1.0) as usize);
        let masks = CellMasks::new(&atlas_pixels(&d, glyphs, FONT_BOLD), glyphs.chars().count(), w, h, *INK, true, false);
        let noise = (0..NOISE * NOISE).map(|i| ((hash3((i % NOISE) as i32, (i / NOISE) as i32, 9) - 0.5) * 256.0) as i32).collect();
        Over { dims: d, masks, fine, noise }
    }

    /// `air` in 1/65280ths, `fine` x `fine` texels a cell; `ink`: each cell's
    /// colour and character (0 none, else its slot + 1)
    /// The air blended smoothly over the screen, the characters over it (a scene's `fs_picture`)
    pub fn draw(&self, frame: &mut Frame, air: &[[i32; 3]], ink: &[[u8; 4]]) {
        let d = &self.dims;
        let (w, fine) = (frame.w, self.fine);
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
                let r = y / ch;
                // left and right of all light the row is black: nothing to blend there
                let lit = |i: usize| air[r0 * ac + i] != [0; 3] || air[r1 * ac + i] != [0; 3] || (r < rows && ink[r * cols + i / fine][3] != 0);
                let Some(from) = (0..ac).find(|&i| lit(i)) else {
                    out.fill(0);
                    continue;
                };
                let to = (0..ac).rev().find(|&i| lit(i)).unwrap_or(from);
                // (a cell is cw pixels, and a texel reaches half way into its neighbours)
                let (from, to) = (from / fine, to / fine);
                let (x0, x1) = ((from * cw).saturating_sub(cw).min(w), ((to + 2) * cw).min(w));
                out[..x0].fill(0);
                out[x1..].fill(0);
                for ((o, a), b) in row.iter_mut().zip(&air[r0 * ac..(r0 + 1) * ac]).zip(&air[r1 * ac..(r1 + 1) * ac]) {
                    *o = [0, 1, 2].map(|j| a[j] + (((b[j] - a[j]) * k) >> 8));
                }
                // the noise: without it so faint a slope shows as bands
                let grain = &self.noise[(y % NOISE) * NOISE..(y % NOISE + 1) * NOISE];
                for ((o, &(c0, c1, k)), noise) in line.iter_mut().zip(&across).zip(grain.iter().cycle()).take(x1).skip(x0) {
                    let (a, b) = (row[c0], row[c1]);
                    *o = [0, 1, 2].map(|j| (a[j] + (((b[j] - a[j]) * k) >> 8) + noise).max(0));
                }
                let ly = y % ch;
                if r < rows {
                    for (c, &[q0, q1, q2, slot]) in ink[r * cols..(r + 1) * cols].iter().enumerate().take(to + 1).skip(from) {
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
                for (o, p) in out.iter_mut().zip(&line).take(x1).skip(x0) {
                    let b = |v: i32| ((v + 128) >> 8).clamp(0, 255) as u32;
                    *o = b(p[0]) << 16 | b(p[1]) << 8 | b(p[2]);
                }
            }
        });
    }
}
