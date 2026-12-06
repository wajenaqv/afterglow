//! Characters over a wash: the screen pass of the sheen and glow families
//! (sheen.wgsl and glow.wgsl `fs_screen`) on the CPU. Behind, every cell's
//! softened colour blended smoothly between cells (as a linear sampler
//! reads a cell-sized texture); on top, at most one glyph per cell, its light
//! added to the wash.
//!
//! The maths is in whole numbers, a colour byte times 256 (so 65280 is full
//! light): two million pixels a frame go much faster that way than in floats,
//! and 1/256 of a colour level is far below what shows. The blend between
//! cells is done in two steps, the way a bilinear blend splits: across, once
//! per row of cells; then down, once per row of pixels, a plain blend of two
//! rows that the compiler turns into vector instructions.

use super::glyphs::{Cover, level_u8};
use super::{Frame, in_bands};
use crate::gpu::AtlasPixels;

/// Full light in the whole-number maths: a byte (255) times 256
pub const ONE: f32 = 255.0 * 256.0;

/// One cell's character: its glyph (0 none, else its slot in the atlas + 1)
/// and its colour in bytes
#[derive(Clone, Copy, Default)]
pub struct Ink {
    pub slot: u8,
    pub rgb: [u8; 3],
}

/// A wash's colours, one per cell, `cols` by `rows` (only red, green, blue are read)
pub struct WashCells<'a> {
    pub rgb: &'a [[f32; 4]],
    pub cols: usize,
    pub rows: usize,
}

/// The glyph atlas and the cell size, for drawing characters into a frame
pub struct Glyphs {
    atlas: AtlasPixels,
    cover: Cover,
    /// a cell in device px (whole numbers: Dims makes cells a whole number of device px)
    cwd: usize,
    chd: usize,
    /// a cell in CSS px, and device px per CSS px
    cw: f32,
    ch: f32,
    dpr: f32,
}

impl Glyphs {
    pub fn new(atlas: AtlasPixels, ink: [f32; 2], cw: f32, ch: f32, dpr: f32) -> Glyphs {
        let (cwd, chd) = ((cw * dpr).round().max(1.0) as usize, (ch * dpr).round().max(1.0) as usize);
        Glyphs { atlas, cover: Cover::new(ink), cwd, chd, cw, ch, dpr }
    }

    /// The whole frame: the wash, plus `inks[cell]`'s glyph in each cell.
    /// `extra(y, line)` may add more light to a row of pixels before it
    /// becomes bytes (the glow family's blooms): red, green, blue one after
    /// the other, in 1/65280ths.
    pub fn draw<E>(&self, frame: &mut Frame, wash: &WashCells, inks: &[Ink], extra: E)
    where
        E: Fn(usize, &mut [i32]) + Sync,
    {
        let (w, cols, rows) = (frame.w, wash.cols, wash.rows);
        // across: each pixel column blends the same two columns of cells on every row
        let across: Vec<(usize, usize, i32)> = (0..w)
            .map(|x| {
                let u = (x as f32 + 0.5) / self.dpr / self.cw - 0.5;
                let c = u.floor();
                let k = ((u - c) * 256.0).round() as i32;
                ((c.max(0.0) as usize).min(cols - 1), ((c + 1.0).max(0.0) as usize).min(cols - 1), k)
            })
            .collect();
        // a row of cells blended across the whole width: rgb per pixel, one after the other
        let blend_across = |r: usize, out: &mut [i32]| {
            let cells = &wash.rgb[r * cols..(r + 1) * cols];
            let fixed: Vec<[i32; 3]> = cells.iter().map(|c| [0, 1, 2].map(|j| (c[j].clamp(0.0, 2.0) * ONE) as i32)).collect();
            for (p, &(c0, c1, k)) in out.chunks_exact_mut(3).zip(&across) {
                let (a, b) = (fixed[c0], fixed[c1]);
                for j in 0..3 {
                    p[j] = a[j] + (((b[j] - a[j]) * k) >> 8);
                }
            }
        };
        // each cell's ink: its weight level, and its colour times 256/255 (so colour x coverage(0..255) is in 1/65280ths)
        let ink_of = |ink: Ink| (level_u8(ink.rgb[0], ink.rgb[1], ink.rgb[2]), ink.rgb.map(|v| ((v as u32 * 256 + 127) / 255) as i32));
        in_bands(&mut frame.px, w, |y0, band| {
            let mut line = vec![0i32; 3 * w];
            // the two rows of cells blended across that the current pixel row lies between
            let (mut top, mut low) = (vec![0i32; 3 * w], vec![0i32; 3 * w]);
            let mut have: Option<(usize, usize)> = None;
            for (i, out) in band.chunks_mut(w).enumerate() {
                let y = y0 + i;
                // which two rows of cells, and how far between them
                let v = (y as f32 + 0.5) / self.dpr / self.ch - 0.5;
                let r = v.floor();
                let k = ((v - r) * 256.0).round() as i32;
                let (r0, r1) = ((r.max(0.0) as usize).min(rows - 1), ((r + 1.0).max(0.0) as usize).min(rows - 1));
                if have != Some((r0, r1)) {
                    // moved down a row of cells: the old lower row is the new top one
                    if have.is_some_and(|(_, old1)| old1 == r0) {
                        std::mem::swap(&mut top, &mut low);
                    } else {
                        blend_across(r0, &mut top);
                    }
                    blend_across(r1, &mut low);
                    have = Some((r0, r1));
                }
                // down: the same blend for every number in the row
                for ((p, &a), &b) in line.iter_mut().zip(&top).zip(&low) {
                    *p = a + (((b - a) * k) >> 8);
                }
                // the characters: this pixel row is row `ly` of its cells
                let row = (y / self.chd).min(rows - 1);
                let ly = y - row * self.chd;
                if ly < self.atlas.slot_h {
                    let glyph_row = &self.atlas.px[ly * self.atlas.w..(ly + 1) * self.atlas.w];
                    for c in 0..cols {
                        let ink = inks[row * cols + c];
                        if ink.slot == 0 {
                            continue;
                        }
                        let (level, q) = ink_of(ink);
                        let x0 = c * self.cwd;
                        let from = (ink.slot as usize - 1) * self.atlas.slot_w;
                        for lx in 0..self.cwd.min(w.saturating_sub(x0)) {
                            let raw = glyph_row[from + lx];
                            if raw != 0 {
                                let cover = self.cover.get(level, raw) as i32;
                                let p = &mut line[(x0 + lx) * 3..(x0 + lx) * 3 + 3];
                                p[0] += q[0] * cover;
                                p[1] += q[1] * cover;
                                p[2] += q[2] * cover;
                            }
                        }
                    }
                }
                extra(y, &mut line);
                for (o, p) in out.iter_mut().zip(line.chunks_exact(3)) {
                    let b = |v: i32| ((v + 128) >> 8).clamp(0, 255) as u32;
                    *o = b(p[0]) << 16 | b(p[1]) << 8 | b(p[2]);
                }
            }
        });
    }
}

/// Softened by a 5 x 5 binomial blur, cells at the edge repeated (sheen.wgsl
/// `fs_blur`), all four numbers of each cell
pub fn blur4(cols: usize, rows: usize, src: &[[f32; 4]]) -> Vec<[f32; 4]> {
    const W: [f32; 5] = [0.0625, 0.25, 0.375, 0.25, 0.0625];
    let mut across = vec![[0.0f32; 4]; cols * rows];
    in_bands(&mut across, cols, |r0, band| {
        for (i, line) in band.chunks_mut(cols).enumerate() {
            let src_row = &src[(r0 + i) * cols..(r0 + i + 1) * cols];
            for (c, o) in line.iter_mut().enumerate() {
                let mut s = [0.0; 4];
                for (k, w) in W.iter().enumerate() {
                    let v = src_row[(c as i64 + k as i64 - 2).clamp(0, cols as i64 - 1) as usize];
                    for j in 0..4 {
                        s[j] += w * v[j];
                    }
                }
                *o = s;
            }
        }
    });
    let mut out = vec![[0.0f32; 4]; cols * rows];
    in_bands(&mut out, cols, |r0, band| {
        for (i, line) in band.chunks_mut(cols).enumerate() {
            let r = (r0 + i) as i64;
            for (c, o) in line.iter_mut().enumerate() {
                let mut s = [0.0; 4];
                for (k, w) in W.iter().enumerate() {
                    let v = across[(r + k as i64 - 2).clamp(0, rows as i64 - 1) as usize * cols + c];
                    for j in 0..4 {
                        s[j] += w * v[j];
                    }
                }
                *o = s;
            }
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur4_matches_the_wash_blur() {
        let (cols, rows) = (11, 7);
        let src: Vec<[f32; 4]> = (0..cols * rows).map(|i| [(i % 5) as f32, (i % 3) as f32, 0.5, (i % 7) as f32]).collect();
        let mut w = super::super::wash::Wash::new(cols, rows);
        for (d, s) in w.rgb.iter_mut().zip(&src) {
            *d = [s[0], s[1], s[3]];
        }
        let a = w.blurred();
        let b = blur4(cols, rows, &src);
        for (x, y) in a.rgb.iter().zip(&b) {
            assert!((x[0] - y[0]).abs() < 1e-5 && (x[1] - y[1]).abs() < 1e-5 && (x[2] - y[3]).abs() < 1e-5);
        }
    }

    #[test]
    fn the_wash_is_sampled_like_a_linear_sampler() {
        // two cells side by side, black and white: the middle of each is its own colour, between them a blend
        let atlas = AtlasPixels { px: vec![0; 5 * 11], w: 5, h: 11, slot_w: 5, slot_h: 11 };
        let g = Glyphs::new(atlas, [1.0, 1.0], 4.0, 10.0, 1.0);
        let rgb = [[0.0; 4], [1.0; 4]];
        let mut frame = Frame::new(8, 10);
        g.draw(&mut frame, &WashCells { rgb: &rgb, cols: 2, rows: 1 }, &[Ink::default(); 2], |_, _| {});
        let red = |x: usize| (frame.px[5 * 8 + x] >> 16) as u8;
        assert_eq!(red(0), 0);
        assert_eq!(red(7), 255);
        // pixel 4's middle (4.5) is 5/8 of the way from the first cell's middle (2) to the second's (6)
        assert!((red(4) as i32 - 159).abs() <= 1, "{}", red(4));
    }
}
