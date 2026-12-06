//! Glyphs on the CPU: the same atlas the shaders read (gpu.rs `atlas_pixels`),
//! with the shaders' ink weight worked out ahead of time.
//!
//! The shaders draw a glyph's coverage raised to a power that goes from
//! INK[0] for black ink to INK[1] for white ink (common.wgsl `glyphCover`:
//! Chrome draws bright text heavier). Raising every pixel to a power is slow,
//! so here the ink's brightness is taken in 64 steps (the web's `makeMasks`
//! trick, finer: 16 left the CPU's glyphs 0.5% brighter than the card's) and
//! each step's curve is a table, or a ready mask per glyph.

use crate::gpu::AtlasPixels;

/// How many ink weights: an ink's brightness is rounded to one of these
pub const LEVELS: usize = 64;

/// An ink's brightness (the shaders' luminance), colour 0..1
#[inline]
pub fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// Which ink weight a colour (0..1) is drawn with
#[inline]
pub fn level(c: [f32; 3]) -> usize {
    (luma(c).clamp(0.0, 1.0) * (LEVELS - 1) as f32 + 0.5) as usize
}

/// The same for a colour in bytes
#[inline]
pub fn level_u8(r: u8, g: u8, b: u8) -> usize {
    // luminance * 15, in whole numbers: (2126 r + 7152 g + 722 b) / (10000 * 255) * 15, rounded
    let l = 2126 * r as u32 + 7152 * g as u32 + 722 * b as u32;
    ((l * (LEVELS as u32 - 1) + 10000 * 255 / 2) / (10000 * 255)) as usize
}

/// The power a level's ink raises coverage to
pub fn power(level: usize, ink: [f32; 2]) -> f32 {
    ink[0] + (ink[1] - ink[0]) * level as f32 / (LEVELS - 1) as f32
}

/// Coverage (0..255) after the ink weight of each level, as tables
pub struct Cover {
    table: Vec<[u8; 256]>,
}

impl Cover {
    pub fn new(ink: [f32; 2]) -> Cover {
        let table = (0..LEVELS)
            .map(|l| {
                let p = power(l, ink);
                let mut row = [0u8; 256];
                for (raw, v) in row.iter_mut().enumerate() {
                    *v = super::byte((raw as f32 / 255.0).powf(p));
                }
                row
            })
            .collect();
        Cover { table }
    }

    #[inline]
    pub fn get(&self, level: usize, raw: u8) -> u8 {
        self.table[level][raw as usize]
    }
}

/// Every glyph of a grid as a ready mask per ink weight, the size of one cell
/// in device px. For a direct scene it is what night.wgsl's `softInk` reads
/// for a cell: the glyph softened sideways (half itself, a quarter each
/// neighbour column) and, for `soft` scenes, up and down as well. For a lit
/// scene (`sideways` false) it is the glyph as it is (`glyphInk`).
pub struct CellMasks {
    pub w: usize,
    pub h: usize,
    glyphs: usize,
    data: Vec<u8>,
}

impl CellMasks {
    /// `w` by `h`: a cell in device px; `glyphs`: how many slots the atlas has
    pub fn new(atlas: &AtlasPixels, glyphs: usize, w: usize, h: usize, ink: [f32; 2], sideways: bool, soft: bool) -> CellMasks {
        let (sw, sh) = (atlas.slot_w, atlas.slot_h);
        let mut data = vec![0u8; glyphs * LEVELS * w * h];
        let mut cover = vec![0f32; sw * sh];
        let mut side = vec![0f32; sw * sh];
        for g in 0..glyphs {
            for l in 0..LEVELS {
                let p = power(l, ink);
                for y in 0..sh {
                    for x in 0..sw {
                        let raw = atlas.px[y * atlas.w + g * sw + x];
                        cover[y * sw + x] = if raw == 0 { 0.0 } else { (raw as f32 / 255.0).powf(p) };
                    }
                }
                // sideways: the neighbours clamped to the slot, like the shader
                for y in 0..sh {
                    for x in 0..sw {
                        let (l, r) = (x.saturating_sub(1), (x + 1).min(sw - 1));
                        side[y * sw + x] = if sideways { 0.5 * cover[y * sw + x] + 0.25 * cover[y * sw + l] + 0.25 * cover[y * sw + r] } else { cover[y * sw + x] };
                    }
                }
                let out = &mut data[(g * LEVELS + l) * w * h..(g * LEVELS + l + 1) * w * h];
                for y in 0..h.min(sh) {
                    for x in 0..w.min(sw) {
                        let v = if soft {
                            let (u, d) = (y.saturating_sub(1), (y + 1).min(sh - 1));
                            0.5 * side[y * sw + x] + 0.25 * side[u * sw + x] + 0.25 * side[d * sw + x]
                        } else {
                            side[y * sw + x]
                        };
                        out[y * w + x] = super::byte(v);
                    }
                }
            }
        }
        CellMasks { w, h, glyphs, data }
    }

    /// Glyph `g` (its slot in the atlas, from 0) at ink weight `level`: w * h coverages, row by row
    #[inline]
    pub fn get(&self, g: usize, level: usize) -> &[u8] {
        let g = g.min(self.glyphs.saturating_sub(1));
        let n = self.w * self.h;
        &self.data[(g * LEVELS + level) * n..(g * LEVELS + level + 1) * n]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_span_black_to_white() {
        assert_eq!(level([0.0; 3]), 0);
        assert_eq!(level([1.0; 3]), LEVELS - 1);
        assert_eq!(level_u8(0, 0, 0), 0);
        assert_eq!(level_u8(255, 255, 255), LEVELS - 1);
        for (r, g, b) in [(51, 255, 153), (200, 10, 90), (12, 12, 200)] {
            let f = [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0];
            assert_eq!(level_u8(r, g, b), level(f), "{r} {g} {b}");
        }
    }

    #[test]
    fn cover_follows_the_power() {
        let c = Cover::new([1.3, 0.45]);
        assert_eq!(c.get(0, 0), 0);
        assert_eq!(c.get(0, 255), 255);
        assert_eq!(c.get(LEVELS - 1, 255), 255);
        // white ink is heavier than black ink at half coverage
        assert!(c.get(LEVELS - 1, 128) > c.get(0, 128));
    }
}
