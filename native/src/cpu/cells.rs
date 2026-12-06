//! A grid of characters turned into pixels: what night.wgsl's `fs_glyph`
//! does for a grid a scene laid out itself (`DIRECT` + `BYTES`), on the CPU.
//! Each cell holds red, green, blue and a glyph slot (0 blank, else the
//! glyph's place in the atlas + 1); a lit cell is its colour times the
//! glyph's mask. Plus the CRT look: scanlines and a vignette.

use super::glyphs::{CellMasks, level_u8};
use super::{Frame, in_bands, pack};
use crate::gpu::{AtlasPixels, Dims, INK};

pub struct Cells {
    masks: CellMasks,
    pub cols: usize,
    pub rows: usize,
    crt: Option<Crt>,
}

/// The CRT look, worked out for one size of picture
struct Crt {
    dpr: f32,
    /// the picture's middle and the vignette's scale, CSS px
    mid: (f32, f32),
    scale: (f32, f32),
}

impl Crt {
    /// How much of a pixel's light the scanlines and vignette leave, 0..1
    #[inline]
    fn row(&self, y: usize) -> (f32, f32) {
        let css_y = (y as f32 + 0.5) / self.dpr;
        // every third CSS pixel row is darkened
        let scan = if css_y.floor() % 3.0 == 2.0 { 0.74 } else { 1.0 };
        let dy = (css_y - self.mid.1) / self.scale.1;
        (scan, dy * dy)
    }
    #[inline]
    fn at(&self, x: usize, dy2: f32) -> f32 {
        let dx = ((x as f32 + 0.5) / self.dpr - self.mid.0) / self.scale.0;
        let d2 = dx * dx + dy2;
        // 1 at the corners; darkening from 0.55 of the way there
        if d2 <= 0.55 * 0.55 {
            return 1.0;
        }
        1.0 - 0.6 * ((d2.sqrt() - 0.55) / 0.45).clamp(0.0, 1.0)
    }
}

impl Cells {
    /// `glyphs`: how many slots the atlas has; `direct`: a direct scene's glyphs
    /// (softened sideways), else a lit scene's; `soft`: blur glyphs up and down too
    pub fn new(atlas: &AtlasPixels, glyphs: usize, d: &Dims, crt: bool, direct: bool, soft: bool) -> Cells {
        let (w, h) = ((d.cw * d.dpr).round().max(1.0) as usize, (d.ch * d.dpr).round().max(1.0) as usize);
        let masks = CellMasks::new(atlas, glyphs, w, h, *INK, direct, soft);
        let crt = crt.then(|| Crt { dpr: d.dpr, mid: (0.5 * d.w, 0.5 * d.h), scale: (std::f32::consts::FRAC_1_SQRT_2 * d.w, std::f32::consts::FRAC_1_SQRT_2 * d.h) });
        Cells { masks, cols: d.cols as usize, rows: d.rows as usize, crt }
    }

    /// Draw the grid (`cell`: 4 bytes a cell, row by row) over the whole frame
    pub fn draw(&self, frame: &mut Frame, cell: &[u8]) {
        let (fw, cw, ch) = (frame.w, self.masks.w, self.masks.h);
        let (cols, rows) = (self.cols, self.rows);
        in_bands(&mut frame.px, fw, |y0, band| {
            band.fill(0);
            let band_rows = band.len() / fw;
            for by in 0..band_rows {
                let y = y0 + by;
                let (r, ly) = (y / ch, y % ch);
                if r >= rows {
                    continue;
                }
                let line = &mut band[by * fw..(by + 1) * fw];
                let crt = self.crt.as_ref().map(|c| (c, c.row(y)));
                for c in 0..cols {
                    let k = (r * cols + c) * 4;
                    let slot = cell[k + 3];
                    if slot == 0 {
                        continue;
                    }
                    let (q0, q1, q2) = (cell[k], cell[k + 1], cell[k + 2]);
                    let mask = &self.masks.get(slot as usize - 1, level_u8(q0, q1, q2))[ly * cw..(ly + 1) * cw];
                    let x0 = c * cw;
                    for (lx, &m) in mask.iter().enumerate() {
                        let x = x0 + lx;
                        if x >= fw {
                            break;
                        }
                        if m == 0 {
                            continue;
                        }
                        let m = m as u32;
                        // colour times coverage, rounded: (q m + 127) / 255
                        let mut v = [(q0 as u32 * m + 127) / 255, (q1 as u32 * m + 127) / 255, (q2 as u32 * m + 127) / 255];
                        if let Some((crt, (scan, dy2))) = &crt {
                            let f = scan * crt.at(x, *dy2);
                            v = v.map(|v| (v as f32 * f + 0.5) as u32);
                        }
                        line[x] = pack(v[0] as u8, v[1] as u8, v[2] as u8);
                    }
                }
            }
        });
    }
}
