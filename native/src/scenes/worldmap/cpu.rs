//! The world map drawn on the CPU: what worldmap.wgsl's `fs_map` does, pixel
//! for pixel. The glow blended between the cells, the cities' halos, and the
//! characters, all added up.

use crate::cpu::glyphs::{CellMasks, level_u8};
use crate::cpu::{Frame, byte, in_bands, pack};
use crate::gpu::{Dims, FONT_BOLD, INK, atlas_pixels};

pub struct Draw {
    masks: CellMasks,
    cols: usize,
    rows: usize,
    /// a cell in CSS px, and device px a CSS px
    cw: f32,
    ch: f32,
    dpr: f32,
}

/// A city's halo at d of its radius from the middle (worldmap.wgsl `halo`)
fn halo(d: f32, land: [f32; 3]) -> [f32; 3] {
    let mix = |a: f32, b: f32, f: f32| a + (b - a) * f;
    if d < 0.08 {
        return [mix(1.0, 0.75, d / 0.08); 3];
    }
    if d < 0.22 {
        let f = (d - 0.08) / 0.14;
        return land.map(|v| mix(1.0, v, f) * mix(0.75, 0.32, f));
    }
    if d < 0.55 {
        return land.map(|v| v * mix(0.32, 0.08, (d - 0.22) / 0.33));
    }
    land.map(|v| v * mix(0.08, 0.0, (d - 0.55) / 0.45))
}

impl Draw {
    pub fn new(d: &Dims, glyphs: &str) -> Draw {
        let atlas = atlas_pixels(d, glyphs, FONT_BOLD);
        let (w, h) = ((d.cw * d.dpr).round().max(1.0) as usize, (d.ch * d.dpr).round().max(1.0) as usize);
        // crisp, like the shader's `mapCell`
        let masks = CellMasks::new(&atlas, glyphs.chars().count(), w, h, *INK, false, false);
        Draw { masks, cols: d.cols as usize, rows: d.rows as usize, cw: d.cw, ch: d.ch, dpr: d.dpr }
    }

    /// `cell`: 4 bytes a cell (colour and glyph slot, 0 blank); `glow`: a
    /// cell's glow and how much of a halo it lets through; `cities`: each
    /// halo's place (CSS px), radius and strength, in the colour `land`
    pub fn draw(&self, frame: &mut Frame, cell: &[u8], glow: &[[f32; 4]], cities: &[[f32; 4]], land: [f32; 3]) {
        let (fw, cols, rows) = (frame.w, self.cols, self.rows);
        let (mw, mh) = (self.masks.w, self.masks.h);
        // between which two cells a point lies, and how far along (clamped at the edges)
        let between = |p: f32, n: usize| {
            let i = p.floor();
            ((i.max(0.0) as usize).min(n - 1), ((i + 1.0).max(0.0) as usize).min(n - 1), p - i)
        };
        in_bands(&mut frame.px, fw, |y0, band| {
            // one row of the picture's light at a time
            let mut light = vec![[0.0f32; 3]; fw];
            // the glow of the two cell rows a pixel row lies between, blended down
            let mut column = vec![[0.0f32; 4]; cols];
            for (by, line) in band.chunks_mut(fw).enumerate() {
                let y = y0 + by;
                let css_y = (y as f32 + 0.5) / self.dpr;
                light.fill([0.0; 3]);

                // ---- the glow ----
                let (r0, r1, fy) = between(css_y / self.ch - 0.5, rows);
                let mut any = false;
                for c in 0..cols {
                    let (a, b) = (glow[r0 * cols + c], glow[r1 * cols + c]);
                    column[c] = [a[0] + (b[0] - a[0]) * fy, a[1] + (b[1] - a[1]) * fy, a[2] + (b[2] - a[2]) * fy, a[3] + (b[3] - a[3]) * fy];
                    any |= column[c][0] + column[c][1] + column[c][2] > 0.0;
                }
                let glow_at = |x: usize| {
                    let (c0, c1, fx) = between((x as f32 + 0.5) / self.dpr / self.cw - 0.5, cols);
                    let (a, b) = (column[c0], column[c1]);
                    [a[0] + (b[0] - a[0]) * fx, a[1] + (b[1] - a[1]) * fx, a[2] + (b[2] - a[2]) * fx, a[3] + (b[3] - a[3]) * fx]
                };
                if any {
                    for (x, l) in light.iter_mut().enumerate() {
                        let g = glow_at(x);
                        *l = [g[0], g[1], g[2]];
                    }
                }

                // ---- the cities' halos ----
                for city in cities {
                    let [cx, cy, radius, strength] = *city;
                    let dy = css_y - cy;
                    if dy.abs() >= radius {
                        continue;
                    }
                    let reach = (radius * radius - dy * dy).sqrt();
                    let x0 = (((cx - reach) * self.dpr).floor().max(0.0) as usize).min(fw);
                    let x1 = (((cx + reach) * self.dpr).ceil().max(0.0) as usize + 1).min(fw);
                    for (x, l) in light.iter_mut().enumerate().take(x1).skip(x0) {
                        let dx = (x as f32 + 0.5) / self.dpr - cx;
                        let d = (dx * dx + dy * dy).sqrt() / radius;
                        if d < 1.0 {
                            let (h, through) = (halo(d, land), glow_at(x)[3]);
                            *l = [l[0] + h[0] * strength * through, l[1] + h[1] * strength * through, l[2] + h[2] * strength * through];
                        }
                    }
                }

                // ---- the characters ----
                let (r, ly) = (y / mh, y % mh);
                if r < rows {
                    for c in 0..cols {
                        let k = (r * cols + c) * 4;
                        let slot = cell[k + 3];
                        if slot == 0 {
                            continue;
                        }
                        let q = [cell[k], cell[k + 1], cell[k + 2]];
                        let mask = &self.masks.get(slot as usize - 1, level_u8(q[0], q[1], q[2]))[ly * mw..(ly + 1) * mw];
                        for (l, &m) in light[(c * mw).min(fw)..].iter_mut().zip(mask) {
                            if m != 0 {
                                let ink = m as f32 / (255.0 * 255.0);
                                *l = [l[0] + q[0] as f32 * ink, l[1] + q[1] as f32 * ink, l[2] + q[2] as f32 * ink];
                            }
                        }
                    }
                }

                for (p, l) in line.iter_mut().zip(&light) {
                    *p = pack(byte(l[0]), byte(l[1]), byte(l[2]));
                }
            }
        });
    }
}
