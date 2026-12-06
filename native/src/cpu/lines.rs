//! Thin lines whose light adds up (the black hole's trails): one pixel wide,
//! anti-aliased the way Xiaolin Wu's lines are. Along the line's long axis
//! each pixel column (or row) gets the line's light once, shared between the
//! two pixels the line passes between, so a line has the same light per
//! pixel of length at any angle, like a graphics card's line.

use super::Light;

/// Add a line from (x0, y0) to (x1, y1) (pixels of `to`, pixel middles at
/// .5), its colour going from `c0` to `c1`. Fractions of a pixel at the ends count.
pub fn add(to: &mut Light, x0: f32, y0: f32, x1: f32, y1: f32, c0: [f32; 3], c1: [f32; 3]) {
    let w = to.w;
    add_rows(&mut to.rgb, w, 0, [x0, y0, x1, y1], c0, c1, None, 0.0);
}

/// The same into some rows of a picture `w` pixels wide: `px` holds rows
/// `top..` of it (a band, as `in_bands` hands them out); the rest of the line
/// is left to the other bands. With `bytes: Some(up)`, each pixel's colour is
/// first cut to a byte's step, the way a graphics card adds a line into an
/// 8-bit picture (so a very faint line adds nothing at all): rounded up from
/// `up` of a step (0.5: to the nearest, 0: always down).
///
/// `width` 0: one pixel's worth of light per column, like a card's plain
/// line. Otherwise the line is a rectangle that wide: Direct3D draws lines
/// that way (1.4 px wide) into a picture with several samples a pixel.
#[allow(clippy::too_many_arguments)]
pub fn add_rows(px: &mut [[f32; 3]], w: usize, top: usize, at: [f32; 4], c0: [f32; 3], c1: [f32; 3], bytes: Option<f32>, width: f32) {
    let [x0, y0, x1, y1] = at;
    let (dx, dy) = (x1 - x0, y1 - y0);
    let steep = dy.abs() > dx.abs();
    // walk along the long axis: u is along it, v across (swapped for steep lines)
    let (u0, v0, u1, v1, c0, c1) = if steep { (y0, x0, y1, x1, c0, c1) } else { (x0, y0, x1, y1, c0, c1) };
    let (u0, v0, u1, v1, c0, c1) = if u0 > u1 { (u1, v1, u0, v0, c1, c0) } else { (u0, v0, u1, v1, c0, c1) };
    let len = u1 - u0;
    if len < 1e-6 {
        // a dot: its light by its own (tiny) length is next to nothing; a whole point is wrong too, so drop it
        return;
    }
    let slope = (v1 - v0) / len;
    let span = if width > 0.0 { width * (1.0 + slope * slope).sqrt() } else { 1.0 };
    // pixel columns whose middles (k + 0.5) lie between u0 and u1, plus the partly covered ends
    let first = (u0 - 0.5).floor() as i32;
    let last = (u1 - 0.5).floor() as i32 + 1;
    // the rows this band holds, and the columns
    let (y_lo, y_hi, w_i) = (top as i32, (top + px.len() / w.max(1)) as i32, w as i32);
    let (lo_u, hi_u, lo_v, hi_v) = if steep { (y_lo, y_hi, 0, w_i) } else { (0, w_i, y_lo, y_hi) };
    let step = |v: f32| match bytes {
        Some(up) => (v.clamp(0.0, 1.0) * 255.0 + up).floor() / 255.0,
        None => v,
    };
    for k in first.max(lo_u)..=last.min(hi_u - 1) {
        // how much of this column's unit of length the line covers
        let (a, b) = ((k as f32).max(u0), (k as f32 + 1.0).min(u1));
        let part = b - a;
        if part <= 0.0 {
            continue;
        }
        let um = 0.5 * (a + b);
        // the rows (across) the line covers in this column: one pixel's worth,
        // or a rectangle `width` wide cut by the column (wider when slanted)
        let vc = v0 + slope * (um - u0);
        let (lo, hi) = (vc - 0.5 * span, vc + 0.5 * span);
        let (j0, j1) = (lo.floor() as i32, hi.floor() as i32);
        if j1 < lo_v || j0 >= hi_v {
            continue;
        }
        let t = ((um - u0) / len).clamp(0.0, 1.0);
        let c = [step(c0[0] + (c1[0] - c0[0]) * t), step(c0[1] + (c1[1] - c0[1]) * t), step(c0[2] + (c1[2] - c0[2]) * t)];
        for vv in j0.max(lo_v)..=j1.min(hi_v - 1) {
            let share = hi.min(vv as f32 + 1.0) - lo.max(vv as f32);
            if share <= 0.0 {
                continue;
            }
            let (x, y) = if steep { (vv, k) } else { (k, vv) };
            let p = &mut px[(y - y_lo) as usize * w + x as usize];
            let s = part * share;
            p[0] += c[0] * s;
            p[1] += c[1] * s;
            p[2] += c[2] * s;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn total(l: &Light) -> f32 {
        l.rgb.iter().map(|c| c[0]).sum()
    }

    #[test]
    fn light_per_length_along_the_long_axis() {
        for (x0, y0, x1, y1) in [(2.0, 5.5, 18.0, 5.5), (5.5, 2.0, 5.5, 18.0), (2.0, 2.0, 18.0, 13.0), (18.0, 13.0, 2.0, 2.0), (3.3, 17.1, 16.7, 4.2)] {
            let mut l = Light::new(24, 24);
            add(&mut l, x0, y0, x1, y1, [1.0; 3], [1.0; 3]);
            let along = (x1 - x0).abs().max((y1 - y0).abs());
            assert!((total(&l) - along).abs() < 1e-3, "{x0},{y0} -> {x1},{y1}: {} vs {along}", total(&l));
        }
    }

    #[test]
    fn a_line_on_pixel_middles_is_crisp() {
        let mut l = Light::new(10, 10);
        add(&mut l, 1.0, 4.5, 9.0, 4.5, [1.0; 3], [1.0; 3]);
        for x in 1..9 {
            assert!((l.rgb[4 * 10 + x][0] - 1.0).abs() < 1e-5);
            assert_eq!(l.rgb[3 * 10 + x][0], 0.0);
        }
    }

    #[test]
    fn off_the_picture_is_clipped() {
        let mut l = Light::new(8, 8);
        add(&mut l, -20.0, -3.0, 30.0, 12.0, [1.0; 3], [0.0; 3]);
        assert!(total(&l) > 0.0);
    }

    #[test]
    fn bands_add_up_to_the_whole() {
        let lines = [[2.0, 5.5, 18.0, 5.5], [5.5, 2.0, 5.5, 18.0], [2.0, 2.0, 18.0, 13.0], [3.3, 17.1, 16.7, 4.2], [-4.0, 9.0, 30.0, 11.0]];
        let mut whole = Light::new(24, 20);
        for l in lines {
            add(&mut whole, l[0], l[1], l[2], l[3], [0.3, 0.6, 1.0], [1.0, 0.2, 0.0]);
        }
        let mut banded = Light::new(24, 20);
        for (top, rows) in [(0, 7), (7, 6), (13, 7)] {
            let band = &mut banded.rgb[top * 24..(top + rows) * 24];
            for l in lines {
                add_rows(band, 24, top, l, [0.3, 0.6, 1.0], [1.0, 0.2, 0.0], None, 0.0);
            }
        }
        for (a, b) in whole.rgb.iter().zip(&banded.rgb) {
            assert!((a[0] - b[0]).abs() < 1e-6 && (a[2] - b[2]).abs() < 1e-6);
        }
    }

    #[test]
    fn a_wide_line_has_its_width_of_light_along_its_length() {
        for (x0, y0, x1, y1) in [(2.0, 10.5, 30.0, 10.5), (2.0, 2.0, 30.0, 21.0), (6.5, 2.0, 9.0, 28.0)] {
            let mut l = Light::new(32, 32);
            add_rows(&mut l.rgb, 32, 0, [x0, y0, x1, y1], [1.0; 3], [1.0; 3], None, 1.4);
            let long = ((x1 - x0) as f32).hypot(y1 - y0);
            assert!((total(&l) - 1.4 * long).abs() < 0.05 * long, "{x0},{y0} -> {x1},{y1}: {} vs {}", total(&l), 1.4 * long);
        }
    }
}
