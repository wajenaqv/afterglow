//! Pictures laid over a frame (overlay.wgsl `fs_quad` on the CPU): the
//! overlay's clock, corners and card, already made on the CPU as bitmaps
//! holding colour times alpha.

use super::{Frame, in_bands, pack, unpack};

/// A picture: red, green, blue (each times alpha) and alpha, bytes, row by row
pub struct Pic {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[u8; 4]>,
}

impl Pic {
    /// From 4 bytes a pixel (overlay draw.rs `Bitmap::bytes`)
    pub fn from_bytes(w: usize, h: usize, bytes: &[u8]) -> Pic {
        Pic { w, h, px: bytes.chunks_exact(4).map(|p| [p[0], p[1], p[2], p[3]]).collect() }
    }

    /// The picture at texel (x, y), clamped to its edge
    #[inline]
    fn at(&self, x: i64, y: i64) -> [f32; 4] {
        let p = self.px[y.clamp(0, self.h as i64 - 1) as usize * self.w + x.clamp(0, self.w as i64 - 1) as usize];
        [p[0] as f32, p[1] as f32, p[2] as f32, p[3] as f32]
    }
}

/// pixels of a picture worth sharing out between threads (a quarter of 1080p)
const BIG: usize = 500_000;

/// Lay `pic` over the frame with its top-left at (x, y) and stretched to w by h
/// (px of the frame), faded by `alpha`. Each pixel reads the picture where its
/// middle falls, blended between texels when the picture is moved by a
/// fraction or stretched (a linear sampler).
pub fn over(frame: &mut Frame, pic: &Pic, x: f32, y: f32, w: f32, h: f32, alpha: f32) {
    let alpha = alpha.clamp(0.0, 1.0);
    if alpha <= 0.0 || w <= 0.0 || h <= 0.0 || pic.px.is_empty() {
        return;
    }
    let fw = frame.w;
    let (x0, x1) = ((x - 0.5).ceil().max(0.0) as usize, ((x + w - 0.5).ceil().max(0.0) as usize).min(fw));
    let (y0, y1) = ((y - 0.5).ceil().max(0.0) as usize, ((y + h - 0.5).ceil().max(0.0) as usize).min(frame.h));
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let (sx, sy) = (pic.w as f32 / w, pic.h as f32 / h);
    // a picture at its own size on whole pixels reads one texel per pixel
    let exact = sx == 1.0 && sy == 1.0 && x.fract() == 0.0 && y.fract() == 0.0;
    // only the rows the picture covers; threads only for a big picture (a small
    // corner is quicker drawn here than shared out)
    let rows = &mut frame.px[y0 * fw..y1 * fw];
    let draw = |band_y0: usize, band: &mut [u32]| {
        let band_y0 = y0 + band_y0;
        let rows = band.len() / fw;
        for py in band_y0..band_y0 + rows {
            let line = &mut band[(py - band_y0) * fw..(py - band_y0 + 1) * fw];
            let v = (py as f32 + 0.5 - y) * sy - 0.5;
            let (vi, kv) = (v.floor() as i64, v - v.floor());
            for (px, dst) in line.iter_mut().enumerate().take(x1).skip(x0) {
                let s = if exact {
                    pic.at(px as i64 - x as i64, py as i64 - y as i64)
                } else {
                    let u = (px as f32 + 0.5 - x) * sx - 0.5;
                    let (ui, ku) = (u.floor() as i64, u - u.floor());
                    let (a, b, c, d) = (pic.at(ui, vi), pic.at(ui + 1, vi), pic.at(ui, vi + 1), pic.at(ui + 1, vi + 1));
                    let mut s = [0.0; 4];
                    for k in 0..4 {
                        let top = a[k] + (b[k] - a[k]) * ku;
                        let low = c[k] + (d[k] - c[k]) * ku;
                        s[k] = top + (low - top) * kv;
                    }
                    s
                };
                if s[3] <= 0.0 && s[0] <= 0.0 && s[1] <= 0.0 && s[2] <= 0.0 {
                    continue;
                }
                // colour times alpha over what is there: src + dst (1 - src alpha)
                let keep = 1.0 - s[3] / 255.0 * alpha;
                let d = unpack(*dst);
                let mix = |k: usize| (s[k] * alpha + d[k] as f32 * keep + 0.5).clamp(0.0, 255.0) as u8;
                *dst = pack(mix(0), mix(1), mix(2));
            }
        }
    };
    if (x1 - x0) * (y1 - y0) >= BIG {
        in_bands(rows, fw, draw);
    } else {
        draw(0, rows);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn over_blends_premultiplied() {
        let mut f = Frame::new(4, 4);
        f.px.fill(pack(100, 100, 100));
        // half-transparent white: colour times alpha is 128
        let pic = Pic { w: 2, h: 2, px: vec![[128, 128, 128, 128]; 4] };
        over(&mut f, &pic, 1.0, 1.0, 2.0, 2.0, 1.0);
        assert_eq!(unpack(f.px[0]), [100, 100, 100]);
        let [r, _, _] = unpack(f.px[5]);
        assert!((r as i32 - (128 + 50)).abs() <= 1, "{r}");
    }

    #[test]
    fn a_pixel_stretched_covers_the_frame() {
        let mut f = Frame::new(5, 3);
        f.px.fill(pack(200, 0, 0));
        let black = Pic { w: 1, h: 1, px: vec![[0, 0, 0, 255]] };
        over(&mut f, &black, 0.0, 0.0, 5.0, 3.0, 0.5);
        assert!(f.px.iter().all(|&p| unpack(p) == [100, 0, 0]));
    }
}
