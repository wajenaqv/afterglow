//! Fits `assets/glyph-ink.txt` (see src/ink.rs) from Chrome's ink, measured by
//! tools/chrome-ink.js (which runs this when it's done):
//!
//!   cargo run --release --bin glyphink -- <chrome-ink.txt> <glyph-ink.txt>
//!
//! For each weight, size and character: rasterise it as the atlas does, and
//! find the k and g that bring its ink at the 16 levels nearest Chrome's.

use afterglow_native::gpu::{FONT_BOLD, FONT_REGULAR};
use afterglow_native::ink::{self, FIRST, LAST};
use std::collections::HashMap;

/// Headless Edge draws a little heavier than the WebView2 the 0.1.24 reference
/// stills were made in (WS4 saw it on the points family). So its ink is
/// scaled by this before the fit, chosen on the reference pictures themselves:
/// over the GPU picture suite, 1.0 left the stills x1.009 bright on average
/// (195 pass), 0.99 x1.003 (204), 0.985 x0.998 with the least difference
/// (204; light off by 0.89% on average, boxes 1.77%). Clocks and sakura left out.
const CALIBRATE: f32 = 0.985;

/// One weight and size of Chrome's table: each character's ink at the 16 levels
struct Measured {
    weight: u32,
    px: f32,
    ink: HashMap<u32, Vec<f32>>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(from), Some(to)) = (args.first(), args.get(1)) else {
        return eprintln!("usage: glyphink <chrome-ink.txt> <glyph-ink.txt>");
    };
    let text = std::fs::read_to_string(from).unwrap_or_else(|e| panic!("{from}: {e}"));
    let mut sizes: Vec<Measured> = Vec::new();
    let mut source = String::new();
    for line in text.lines() {
        if let Some(c) = line.strip_prefix('#') {
            source += &format!("#   {}\n", c.trim());
            continue;
        }
        let v: Vec<f32> = line.split_whitespace().skip(if line.starts_with("w ") { 1 } else { 0 }).filter_map(|x| x.parse().ok()).collect();
        if line.starts_with("w ") {
            sizes.push(Measured { weight: v[0] as u32, px: v[1], ink: HashMap::new() });
        } else if let Some(m) = sizes.last_mut() {
            m.ink.insert(v[0] as u32, v[1..].to_vec());
        }
    }
    // each size on its own thread (the fit is a few thousand tries a character)
    let lines: Vec<String> = std::thread::scope(|s| {
        let jobs: Vec<_> = sizes
            .iter()
            .map(|m| {
                s.spawn(move || {
                    let font = fontdue::Font::from_bytes(if m.weight == 700 { FONT_BOLD } else { FONT_REGULAR }, fontdue::FontSettings::default()).expect("the bundled font");
                    let mut line = format!("{} {}", m.weight, m.px);
                    for code in FIRST..=LAST {
                        let chr = char::from_u32(code).unwrap();
                        let (_, raw) = font.rasterize(chr, m.px);
                        let chrome = m.ink.get(&code).map(|c| c.iter().map(|v| v * CALIBRATE).collect::<Vec<f32>>());
                        let (k, g) = chrome.map_or((1.0, 1.0), |c| ink::fit(&raw, &c));
                        line += &format!(" {k:.2} {g:.3}");
                    }
                    line
                })
            })
            .collect();
        jobs.into_iter().map(|j| j.join().expect("a fit")).collect()
    });
    let head = format!(
        "# Each character's ink against Chrome's (src/ink.rs): made by `bun tools/chrome-ink.js`, do not edit by hand.\n\
         # <weight> <device px>, then k and g for each character from code {FIRST} to {LAST}; the atlas holds min(1, g * coverage^k).\n\
         # Fitted for the ink curve {:?}, to Chrome's ink x{CALIBRATE} (glyphink.rs CALIBRATE), from its table:\n{source}",
        *afterglow_native::gpu::INK
    );
    std::fs::write(to, head + &lines.join("\n") + "\n").unwrap_or_else(|e| panic!("{to}: {e}"));
    println!("wrote {to}: {} sizes", lines.len());
}
