//! The soft light behind the world map's characters, worked out at the size
//! of the character grid: what each cell's light adds to the glow, and the
//! blur that spreads it.

/// A cell of a glow layer: red, green, blue, and a fourth number that is not
/// used here. (Four floats are one step for the processor, where three are
/// three: the blur runs twice as fast for it.)
pub type Px = [f32; 4];

/// What a cell's light gives the glow: its `wash` (every lit cell, the
/// colour's brightness evened out) and its `bloom` (only bright cells, so
/// dense regions and big cities shine a little further). `m`: the light's
/// strongest channel; `tone`: its brightness on the screen, 0..1.
pub fn sources(light: [f32; 3], m: f32, tone: f32) -> (Px, Px) {
    if m <= 0.0 {
        return ([0.0; 4], [0.0; 4]);
    }
    let bright = (tone - 0.62).max(0.0) / 0.38;
    let scaled = |k: f32| [(light[0] * k).min(1.0), (light[1] * k).min(1.0), (light[2] * k).min(1.0), 0.0];
    (scaled(tone / m), scaled(bright * bright / m))
}

/// Three box blurs in a row come close to a Gaussian blur of deviation
/// `sigma` (in cells): the half widths of the three boxes
pub fn boxes(sigma: f32) -> [usize; 3] {
    let var = 12.0 * sigma * sigma;
    // the widest odd box that is not too wide, and the next odd one up
    let mut low = (var / 3.0 + 1.0).sqrt().floor() as i32;
    if low % 2 == 0 {
        low -= 1;
    }
    let low = low.max(1);
    // how many of the three boxes are the narrower one
    let narrow = ((var - (3 * low * low + 12 * low + 9) as f32) / (-4 * low - 4) as f32).round() as i32;
    [0, 1, 2].map(|k| if k < narrow { (low as usize - 1) / 2 } else { (low as usize + 1) / 2 })
}

/// How many cells a blur of `sigma` reaches to either side
pub fn reach(sigma: f32) -> usize {
    boxes(sigma).iter().sum()
}

/// A part of the grid: columns x0 to x1 and rows y0 to y1 (x1, y1 not included)
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Part {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

/// Blur `px` (a grid `w` cells wide) by `sx` cells across and `sy` down,
/// inside `part` only: everything outside it must be dark, and so must what
/// the blur would carry out of it (so give it the lit cells' box and the
/// blur's reach round it). What lies outside counts as dark. `tmp` is working
/// room (what it holds before and after means nothing).
pub fn blur(px: &mut [Px], tmp: &mut Vec<Px>, w: usize, part: Part, sx: f32, sy: f32) {
    tmp.resize(px.len(), [0.0; 4]);
    if part.x0 >= part.x1 || part.y0 >= part.y1 {
        return;
    }
    // each pass reads one of the two grids and writes the other
    let mut in_tmp = false;
    for (r, across) in boxes(sx).into_iter().map(|r| (r, true)).chain(boxes(sy).into_iter().map(|r| (r, false))) {
        if r == 0 {
            continue;
        }
        let (src, dst): (&[Px], &mut [Px]) = if in_tmp { (tmp, px) } else { (px, tmp) };
        if across { box_across(src, dst, w, part, r) } else { box_down(src, dst, w, part, r) }
        in_tmp = !in_tmp;
    }
    if in_tmp {
        for y in part.y0..part.y1 {
            px[y * w + part.x0..y * w + part.x1].copy_from_slice(&tmp[y * w + part.x0..y * w + part.x1]);
        }
    }
}

#[inline]
fn add(a: Px, b: Px) -> Px {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]
}
#[inline]
fn sub(a: Px, b: Px) -> Px {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
}
#[inline]
fn times(a: Px, k: f32) -> Px {
    [a[0] * k, a[1] * k, a[2] * k, a[3] * k]
}

/// Every cell becomes the mean of the 2r + 1 cells centred on it in its row
/// (a running sum: one cell comes in, one goes out). Four rows go side by
/// side: a running sum has to wait for its own last step, and four of them
/// keep the processor busy meanwhile.
fn box_across(src: &[Px], dst: &mut [Px], w: usize, p: Part, r: usize) {
    const SIDE_BY_SIDE: usize = 4;
    let k = 1.0 / (2 * r + 1) as f32;
    let n = p.x1 - p.x0;
    let mut y = p.y0;
    while y < p.y1 {
        let rows = (p.y1 - y).min(SIDE_BY_SIDE);
        let at = |row: usize, x: usize| src[(y + row) * w + p.x0 + x];
        let mut sum = [[0.0f32; 4]; SIDE_BY_SIDE];
        for (row, s) in sum.iter_mut().enumerate().take(rows) {
            for x in 0..r.min(n) {
                *s = add(*s, at(row, x));
            }
        }
        for x in 0..n {
            for (row, s) in sum.iter_mut().enumerate().take(rows) {
                // what comes into the box round x, less what left it
                let coming = if x + r < n { at(row, x + r) } else { [0.0; 4] };
                let gone = if x > r { at(row, x - r - 1) } else { [0.0; 4] };
                *s = add(*s, sub(coming, gone));
                dst[(y + row) * w + p.x0 + x] = times(*s, k);
            }
        }
        y += rows;
    }
}

/// The same down each column, a row at a time
fn box_down(src: &[Px], dst: &mut [Px], w: usize, p: Part, r: usize) {
    let k = 1.0 / (2 * r + 1) as f32;
    let row = |y: usize| &src[y * w + p.x0..y * w + p.x1];
    let mut sum = vec![[0.0f32; 4]; p.x1 - p.x0];
    for y in p.y0..(p.y0 + r).min(p.y1) {
        for (s, v) in sum.iter_mut().zip(row(y)) {
            *s = add(*s, *v);
        }
    }
    for y in p.y0..p.y1 {
        if y + r < p.y1 {
            for (s, v) in sum.iter_mut().zip(row(y + r)) {
                *s = add(*s, *v);
            }
        }
        for (o, s) in dst[y * w + p.x0..y * w + p.x1].iter_mut().zip(&sum) {
            *o = times(*s, k);
        }
        if y >= p.y0 + r {
            for (s, v) in sum.iter_mut().zip(row(y - r)) {
                *s = sub(*s, *v);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blurred_point_keeps_its_light_and_spreads_as_far_as_asked() {
        for sigma in [1.4f32, 2.3, 5.0, 8.3] {
            let (w, h) = (81, 81);
            let mut px = vec![[0.0f32; 4]; w * h];
            px[40 * w + 40] = [1.0; 4];
            let mut tmp = Vec::new();
            blur(&mut px, &mut tmp, w, Part { x0: 0, y0: 0, x1: w, y1: h }, sigma, sigma);
            let total: f32 = px.iter().map(|c| c[0]).sum();
            assert!((total - 1.0).abs() < 1e-3, "{sigma}: {total}");
            // its spread across (the variance of where the light went)
            let var: f32 = px.iter().enumerate().map(|(i, c)| c[0] * ((i % w) as f32 - 40.0).powi(2)).sum();
            assert!((var.sqrt() - sigma).abs() < 0.25, "{sigma}: {}", var.sqrt());
            // nothing beyond its reach
            let far = 40 + reach(sigma) + 1;
            assert!(px[40 * w + far][0].abs() < 1e-6, "{sigma}");
        }
    }

    #[test]
    fn blurring_a_part_is_blurring_the_whole_when_the_rest_is_dark() {
        let (w, h) = (60, 50);
        let mut whole = vec![[0.0f32; 4]; w * h];
        for (x, y, v) in [(20, 18, 1.0), (27, 22, 0.5), (24, 30, 0.8)] {
            whole[y * w + x] = [v, v * 0.5, v * 0.25, 0.0];
        }
        let mut part = whole.clone();
        let mut tmp = Vec::new();
        let (sx, sy) = (2.1, 1.4);
        blur(&mut whole, &mut tmp, w, Part { x0: 0, y0: 0, x1: w, y1: h }, sx, sy);
        // the lit cells' box, and the blur's reach round it
        let (rx, ry) = (reach(sx), reach(sy));
        blur(&mut part, &mut tmp, w, Part { x0: 20 - rx, y0: 18 - ry, x1: 28 + rx, y1: 31 + ry }, sx, sy);
        for (a, b) in whole.iter().zip(&part) {
            for k in 0..3 {
                assert!((a[k] - b[k]).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn dim_light_washes_and_only_bright_light_blooms() {
        let tone = |m: f32| 1.0 - (-2.2 * m).exp();
        let (wash, bloom) = sources([0.05, 0.1, 0.05], 0.1, tone(0.1));
        assert!(wash[1] > 0.1 && bloom == [0.0; 4]);
        let (wash, bloom) = sources([0.5, 1.0, 0.7], 1.0, tone(1.0));
        assert!(wash[1] > 0.85 && bloom[1] > 0.3);
        assert_eq!(sources([0.0; 3], 0.0, 0.0), ([0.0; 4], [0.0; 4]));
    }
}
