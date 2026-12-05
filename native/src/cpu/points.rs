//! Points of light that add up, two ways:
//!
//!   `Cells`  each point lands in the character cell it falls in (points.wgsl:
//!            the attractor, silk, the jellyfish's samples): light per cell,
//!            turned into characters afterwards
//!   `soft`   a soft round point added into a picture (the glow family's
//!            blooms), its light falling off as exp(-r² / size²)

use super::Light;

/// Light added up per character cell
pub struct Cells {
    pub cols: usize,
    pub rows: usize,
    /// a cell's width and height in screen heights
    cell: (f32, f32),
    pub rgb: Vec<[f32; 3]>,
}

impl Cells {
    /// `cw`, `ch`: a cell, in screen heights
    pub fn new(cols: usize, rows: usize, cw: f32, ch: f32) -> Cells {
        Cells { cols, rows, cell: (cw, ch), rgb: vec![[0.0; 3]; cols * rows] }
    }

    pub fn clear(&mut self) {
        self.rgb.fill([0.0; 3]);
    }

    /// Add a point at (x, y), screen heights from the top-left; off the grid it is dropped
    #[inline]
    pub fn add(&mut self, x: f32, y: f32, c: [f32; 3]) {
        let (cx, cy) = ((x / self.cell.0).floor(), (y / self.cell.1).floor());
        if cx < 0.0 || cy < 0.0 || cx >= self.cols as f32 || cy >= self.rows as f32 {
            return;
        }
        let p = &mut self.rgb[cy as usize * self.cols + cx as usize];
        p[0] += c[0];
        p[1] += c[1];
        p[2] += c[2];
    }
}

/// Add a soft round point centred on (x, y) (pixels of `to`): `k` times `c` in
/// the middle, falling off as exp(-r² / size²); cut where it is under 1/256.
pub fn soft(to: &mut Light, x: f32, y: f32, size: f32, c: [f32; 3], k: f32) {
    if size <= 0.0 || k <= 0.0 {
        return;
    }
    // exp(-r² / s²) < 1/256 past r = s * sqrt(ln 256)
    let reach = size * 2.36;
    let (x0, x1) = ((x - reach).floor().max(0.0) as i32, ((x + reach).ceil() as i32).min(to.w as i32 - 1));
    let (y0, y1) = ((y - reach).floor().max(0.0) as i32, ((y + reach).ceil() as i32).min(to.h as i32 - 1));
    let inv = 1.0 / (size * size);
    for py in y0..=y1 {
        let dy = py as f32 + 0.5 - y;
        for px in x0..=x1 {
            let dx = px as f32 + 0.5 - x;
            let f = (-(dx * dx + dy * dy) * inv).exp();
            if f > 1.0 / 256.0 {
                to.add(px, py, c, k * f);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_land_in_their_cell() {
        let mut g = Cells::new(4, 3, 0.25, 0.5);
        g.add(0.3, 0.6, [1.0, 0.0, 0.0]);
        g.add(0.3, 0.6, [1.0, 0.0, 0.0]);
        g.add(5.0, 0.1, [1.0; 3]); // off the grid
        assert_eq!(g.rgb[4 + 1][0], 2.0);
        assert_eq!(g.rgb.iter().map(|c| c[1]).sum::<f32>(), 0.0);
    }

    #[test]
    fn a_soft_point_peaks_in_the_middle() {
        let mut l = Light::new(21, 21);
        soft(&mut l, 10.5, 10.5, 3.0, [1.0; 3], 1.0);
        let mid = l.rgb[10 * 21 + 10][0];
        assert!((mid - 1.0).abs() < 1e-5);
        assert!(l.rgb[10 * 21 + 13][0] < mid && l.rgb[10 * 21 + 13][0] > 0.2);
        // about pi * size² in all
        let total: f32 = l.rgb.iter().map(|c| c[0]).sum();
        assert!((total - std::f32::consts::PI * 9.0).abs() < 1.0, "{total}");
    }
}
