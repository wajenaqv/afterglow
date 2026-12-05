//! The colour wash behind the characters (the sheen and glow families): a
//! colour per cell, softened, then blended smoothly between cells across the
//! picture, the way a shader samples a cell-sized texture with a linear sampler.

use super::{Frame, byte, in_bands, pack};

/// A colour per character cell
#[derive(Clone)]
pub struct Wash {
    pub cols: usize,
    pub rows: usize,
    pub rgb: Vec<[f32; 3]>,
}

/// Where a row of pixels falls between two rows of cells
#[derive(Clone, Copy)]
pub struct Row {
    r0: usize,
    r1: usize,
    k: f32,
}

impl Wash {
    pub fn new(cols: usize, rows: usize) -> Wash {
        Wash { cols, rows, rgb: vec![[0.0; 3]; cols * rows] }
    }

    /// Softened by a 5 x 5 binomial blur, cells at the edge repeated (sheen.wgsl `fs_blur`)
    pub fn blurred(&self) -> Wash {
        const W: [f32; 5] = [0.0625, 0.25, 0.375, 0.25, 0.0625];
        let (cols, rows) = (self.cols, self.rows);
        let at = |c: i64, r: i64| self.rgb[r.clamp(0, rows as i64 - 1) as usize * cols + c.clamp(0, cols as i64 - 1) as usize];
        // across, then down: the same as the 5 x 5 weights multiplied
        let mut across = vec![[0.0f32; 3]; cols * rows];
        for r in 0..rows {
            for c in 0..cols {
                let mut s = [0.0; 3];
                for (i, w) in W.iter().enumerate() {
                    let v = at(c as i64 + i as i64 - 2, r as i64);
                    for k in 0..3 {
                        s[k] += w * v[k];
                    }
                }
                across[r * cols + c] = s;
            }
        }
        let mut out = Wash::new(cols, rows);
        for r in 0..rows {
            for c in 0..cols {
                let mut s = [0.0; 3];
                for (i, w) in W.iter().enumerate() {
                    let v = across[(r as i64 + i as i64 - 2).clamp(0, rows as i64 - 1) as usize * cols + c];
                    for k in 0..3 {
                        s[k] += w * v[k];
                    }
                }
                out.rgb[r * cols + c] = s;
            }
        }
        out
    }

    /// The cell rows a pixel row at `css_y` (CSS px, its middle) blends, `ch` a cell's height
    #[inline]
    pub fn row(&self, css_y: f32, ch: f32) -> Row {
        let v = css_y / ch - 0.5;
        let r = v.floor();
        let clamp = |r: f32| (r.max(0.0) as usize).min(self.rows - 1);
        Row { r0: clamp(r), r1: clamp(r + 1.0), k: v - r }
    }

    /// The wash at `css_x` on a row (linear between the four nearest cells)
    #[inline]
    pub fn at(&self, row: Row, css_x: f32, cw: f32) -> [f32; 3] {
        let u = css_x / cw - 0.5;
        let c = u.floor();
        let kx = u - c;
        let clamp = |c: f32| (c.max(0.0) as usize).min(self.cols - 1);
        let (c0, c1) = (clamp(c), clamp(c + 1.0));
        let (a, b) = (self.rgb[row.r0 * self.cols + c0], self.rgb[row.r0 * self.cols + c1]);
        let (cc, d) = (self.rgb[row.r1 * self.cols + c0], self.rgb[row.r1 * self.cols + c1]);
        let mut out = [0.0; 3];
        for k in 0..3 {
            let top = a[k] + (b[k] - a[k]) * kx;
            let low = cc[k] + (d[k] - cc[k]) * kx;
            out[k] = top + (low - top) * row.k;
        }
        out
    }

    /// The wash alone over the whole frame (cells `cw` by `ch` CSS px, `dpr` device px each)
    pub fn draw(&self, frame: &mut Frame, cw: f32, ch: f32, dpr: f32) {
        let w = frame.w;
        in_bands(&mut frame.px, w, |y0, band| {
            for (i, line) in band.chunks_mut(w).enumerate() {
                let row = self.row((y0 + i) as f32 / dpr + 0.5 / dpr, ch);
                for (x, p) in line.iter_mut().enumerate() {
                    let c = self.at(row, (x as f32 + 0.5) / dpr, cw);
                    *p = pack(byte(c[0]), byte(c[1]), byte(c[2]));
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_keeps_a_flat_wash_and_spreads_a_point() {
        let mut w = Wash::new(9, 7);
        w.rgb.fill([0.5, 0.25, 1.0]);
        assert!(w.blurred().rgb.iter().all(|c| (c[0] - 0.5).abs() < 1e-5 && (c[2] - 1.0).abs() < 1e-5));
        let mut w = Wash::new(9, 7);
        w.rgb[3 * 9 + 4] = [1.0; 3];
        let b = w.blurred();
        let total: f32 = b.rgb.iter().map(|c| c[0]).sum();
        assert!((total - 1.0).abs() < 1e-5);
        assert!((b.rgb[3 * 9 + 4][0] - 0.375 * 0.375).abs() < 1e-6);
    }

    #[test]
    fn sampling_hits_cell_middles() {
        let mut w = Wash::new(2, 1);
        w.rgb = vec![[0.0; 3], [1.0; 3]];
        let row = w.row(5.0, 10.0);
        assert_eq!(w.at(row, 5.0, 10.0)[0], 0.0); // the first cell's middle
        assert_eq!(w.at(row, 15.0, 10.0)[0], 1.0);
        assert!((w.at(row, 10.0, 10.0)[0] - 0.5).abs() < 1e-6); // between them
    }
}
