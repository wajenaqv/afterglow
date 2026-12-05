//! Thin lines whose light adds up (the black hole's trails): one pixel wide,
//! anti-aliased the way Xiaolin Wu's lines are. Along the line's long axis
//! each pixel column (or row) gets the line's light once, shared between the
//! two pixels the line passes between, so a line has the same light per
//! pixel of length at any angle, like a graphics card's line.

use super::Light;

/// Add a line from (x0, y0) to (x1, y1) (pixels of `to`, pixel middles at
/// .5), its colour going from `c0` to `c1`. Fractions of a pixel at the ends count.
pub fn add(to: &mut Light, x0: f32, y0: f32, x1: f32, y1: f32, c0: [f32; 3], c1: [f32; 3]) {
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
    // pixel columns whose middles (k + 0.5) lie between u0 and u1, plus the partly covered ends
    let first = (u0 - 0.5).floor() as i32;
    let last = (u1 - 0.5).floor() as i32 + 1;
    let (w, h) = (to.w as i32, to.h as i32);
    let (lim_u, lim_v) = if steep { (h, w) } else { (w, h) };
    for k in first.max(0)..=last.min(lim_u - 1) {
        // how much of this column's unit of length the line covers
        let (a, b) = ((k as f32).max(u0), (k as f32 + 1.0).min(u1));
        let part = b - a;
        if part <= 0.0 {
            continue;
        }
        let um = 0.5 * (a + b);
        let v = v0 + slope * (um - u0) - 0.5;
        let vf = v.floor();
        let frac = v - vf;
        let t = ((um - u0) / len).clamp(0.0, 1.0);
        let c = [c0[0] + (c1[0] - c0[0]) * t, c0[1] + (c1[1] - c0[1]) * t, c0[2] + (c1[2] - c0[2]) * t];
        let vi = vf as i32;
        for (vv, share) in [(vi, 1.0 - frac), (vi + 1, frac)] {
            if vv < 0 || vv >= lim_v || share <= 0.0 {
                continue;
            }
            if steep {
                to.add(vv, k, c, part * share);
            } else {
                to.add(k, vv, c, part * share);
            }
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
}
