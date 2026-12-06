//! Each character's ink, evened out against Chrome's.
//!
//! The web wallpapers drew their characters in Chrome, which fits a glyph's
//! strokes to the pixel grid: a flat stroke like '-' or '|' lands on whole
//! pixels, while '.' or ':' keep soft edges. Native draws the same font with
//! fontdue, unhinted, and gives every glyph one ink curve (gpu.rs `INK`), so
//! glyph by glyph its ink was x0.84 to x1.19 Chrome's (measured at 10.25 px).
//!
//! `assets/glyph-ink.txt` holds, per weight, size and character, two numbers
//! k and g; the atlas then holds min(1, g * coverage^k) instead of coverage.
//! They were fitted so that, through the ink curve, each glyph's ink at the
//! 16 brightness levels is as near Chrome's as two numbers get it (Chrome's
//! as headless Edge measures it, scaled to the reference stills: glyphink.rs
//! `CALIBRATE`). The table is
//! generated: `bun tools/chrome-ink.js` measures Chrome (headless Edge) and
//! runs `cargo run --release --bin glyphink` to fit it. Do not edit it by hand.
//!
//! Both renderers read the atlas from `gpu::atlas_pixels`, so the GPU and the
//! CPU stay equal.

use std::sync::LazyLock;

/// The first and last character in the table (printable ASCII); others are left as they are
pub const FIRST: u32 = 33;
pub const LAST: u32 = 126;
const COUNT: usize = (LAST - FIRST + 1) as usize;

/// One weight and size's line: k and g for each character from `FIRST`
struct Row {
    weight: u32,
    px: f32,
    kg: Vec<(f32, f32)>,
}

static TABLE: LazyLock<Vec<Row>> = LazyLock::new(|| parse(include_str!("../assets/glyph-ink.txt")));

/// "700 10.25 k g k g ..." lines; '#' lines are comments
fn parse(text: &str) -> Vec<Row> {
    let mut rows = Vec::new();
    for line in text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let v: Vec<f32> = line.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        if v.len() != 2 + 2 * COUNT {
            continue;
        }
        let kg = v[2..].chunks(2).map(|p| (p[0], p[1])).collect();
        rows.push(Row { weight: v[0] as u32, px: v[1], kg });
    }
    rows
}

/// The weight of one of the bundled fonts
pub fn weight(font: &[u8]) -> Option<u32> {
    // by its bytes: a `const` can be copied, so its address is not one place
    if font == crate::gpu::FONT_BOLD {
        Some(700)
    } else if font == crate::gpu::FONT_REGULAR {
        Some(400)
    } else {
        None
    }
}

/// k and g for `chr` drawn at `px` device px, or None to leave it as it is
/// (another font, a character outside the table, or a size it doesn't cover)
pub fn correction(font: &[u8], px: f32, chr: char) -> Option<(f32, f32)> {
    let w = weight(font)?;
    let code = chr as u32;
    if !(FIRST..=LAST).contains(&code) {
        return None;
    }
    // the nearest size measured (a quarter px apart up to 16 px, a whole px above)
    let row = TABLE.iter().filter(|r| r.weight == w).min_by(|a, b| (a.px - px).abs().total_cmp(&(b.px - px).abs()))?;
    if (row.px - px).abs() > 0.5 {
        return None;
    }
    Some(row.kg[(code - FIRST) as usize])
}

/// A coverage value (0-255) with k and g applied
pub fn apply(v: u8, (k, g): (f32, f32)) -> u8 {
    if v == 0 {
        return 0;
    }
    ((g * (v as f32 / 255.0).powf(k)).min(1.0) * 255.0).round() as u8
}

/// The ink power at brightness level `l` of 16 (the middle of the level), as
/// the shaders' `glyphCover` works it out
fn power(l: usize) -> f32 {
    let lum = (l as f32 + 0.5) / 16.0;
    let ink = *crate::gpu::INK;
    ink[0] + (ink[1] - ink[0]) * lum
}

/// The k and g that bring a glyph's ink nearest `chrome` (its ink at the 16
/// levels): least squares of the relative difference. `raw` is its coverage.
pub fn fit(raw: &[u8], chrome: &[f32]) -> (f32, f32) {
    // each coverage value once, with how many pixels have it
    let mut count = [0u32; 256];
    for &v in raw {
        count[v as usize] += 1;
    }
    let values: Vec<(f32, f32)> = (1..256).filter(|&v| count[v] > 0).map(|v| (v as f32 / 255.0, count[v] as f32)).collect();
    if values.is_empty() || chrome.iter().any(|&c| c < 0.5) {
        return (1.0, 1.0);
    }
    let err = |k: f32, g: f32| -> f32 {
        let mut e = 0.0;
        for (l, &c) in chrome.iter().enumerate() {
            let p = power(l);
            let n: f32 = values.iter().map(|&(r, m)| (g * r.powf(k)).min(1.0).powf(p) * m).sum();
            e += ((n - c) / c).powi(2);
        }
        e
    };
    // a coarse search, then a fine one around the best
    let mut best = (1.0, 1.0, err(1.0, 1.0));
    let mut look = |ks: &[f32], gs: &[f32], best: &mut (f32, f32, f32)| {
        for &k in ks {
            for &g in gs {
                let e = err(k, g);
                if e < best.2 {
                    *best = (k, g, e);
                }
            }
        }
    };
    let steps = |from: f32, to: f32, by: f32| -> Vec<f32> { (0..=((to - from) / by).round() as i32).map(|i| from + i as f32 * by).collect() };
    look(&steps(0.3, 3.0, 0.1), &steps(0.5, 2.0, 0.05), &mut best);
    let (k0, g0) = (best.0, best.1);
    look(&steps((k0 - 0.1).max(0.2), k0 + 0.1, 0.01), &steps((g0 - 0.05).max(0.3), g0 + 0.05, 0.005), &mut best);
    (best.0, best.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_covers_both_weights() {
        assert!(TABLE.iter().any(|r| r.weight == 700));
        assert!(TABLE.iter().any(|r| r.weight == 400));
        assert!(correction(crate::gpu::FONT_BOLD, 10.29, '-').is_some());
        assert!(correction(crate::gpu::FONT_BOLD, 10.29, '░').is_none());
        assert!(correction(crate::gpu::FONT_BOLD, 80.0, '-').is_none());
    }

    #[test]
    fn apply_keeps_the_ends() {
        assert_eq!(apply(0, (1.4, 1.5)), 0);
        assert_eq!(apply(255, (0.8, 1.2)), 255);
        assert_eq!(apply(128, (1.0, 1.0)), 128);
    }
}
