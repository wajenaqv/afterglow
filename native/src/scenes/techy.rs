//! Shared by the techy wallpapers (src/wallpapers/techy.js): radar, circuit,
//! silicon, impossible. Phosphor palettes, the CRT look, small colour maths.

use super::Opts;

pub type Rgb = [f64; 3];

/// A phosphor: its ink, its dim shade, and the blue-white of its first flash
pub struct Phosphor {
    pub ink: Rgb,
    pub dim: Rgb,
    pub flash: Rgb,
}

/// palettes.js PHOSPHORS, by ?tint=: green is the brand's
pub fn phosphor(opts: &Opts) -> Phosphor {
    match opts.get("tint").map(String::as_str) {
        Some("amber") => Phosphor { ink: [1.0, 0.68, 0.2], dim: [0.45, 0.28, 0.06], flash: [1.0, 0.95, 0.8] },
        Some("ice") => Phosphor { ink: [0.55, 0.85, 1.0], dim: [0.18, 0.32, 0.48], flash: [0.95, 0.98, 1.0] },
        Some("white") => Phosphor { ink: [0.88, 0.9, 0.95], dim: [0.32, 0.34, 0.38], flash: [1.0, 1.0, 1.0] },
        _ => Phosphor { ink: [0.2, 1.0, 0.6], dim: [0.08, 0.42, 0.26], flash: [0.85, 1.0, 0.95] },
    }
}

/// Scanlines and a vignette, unless ?crt=0
pub fn crt(opts: &Opts) -> bool {
    opts.get("crt").is_none_or(|v| v != "0")
}

pub fn mixc(a: Rgb, b: Rgb, t: f64) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
pub fn scale(c: Rgb, f: f64) -> Rgb {
    [c[0] * f, c[1] * f, c[2] * f]
}
pub fn rgb64(c: [f32; 3]) -> Rgb {
    [c[0] as f64, c[1] as f64, c[2] as f64]
}

/// `- \ | /` for a line at angle a on the screen
pub fn slope_char(a: f64) -> char {
    let d = a.to_degrees().rem_euclid(180.0);
    ['-', '\\', '|', '/'][((d + 22.5) / 45.0).floor() as usize % 4]
}

/// The item the cursor (px) is within `radius` screen heights of: `at(item)` is its place in screen heights
pub fn over<'a, T>(cursor: Option<(f32, f32)>, h: f32, items: &'a [T], at: impl Fn(&T) -> (f64, f64), radius: f64) -> Option<&'a T> {
    let (x, y) = cursor?;
    let (x, y) = ((x / h) as f64, (y / h) as f64);
    items.iter().find(|i| {
        let (ix, iy) = at(i);
        (x - ix).hypot(y - iy) < radius
    })
}
