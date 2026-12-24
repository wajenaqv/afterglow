//! The words wallpaper: words of your own in the dark, written stroke by stroke
//! in one of ten fonts, with a candle drifting over them so only a part is
//! ever well lit. Wet ink glows and cools. Every ten minutes the words break up
//! into specks and are written again.
//!
//! Reactions: a message's colour runs along the writing in the order it was
//! written, then fades; a waiting app colours the first letter of a line (then
//! of a word, then any letter), the way scribes marked theirs in red; rest the
//! cursor on it 0.8 s and it is seen. A flash brightens it all.
//!
//! writing.rs makes the ink once; each frame only lights it. Five fonts are
//! drawn by a pen and filled with fine characters by how lit they are; the
//! other five are ASCII fonts, whose letters are characters, drawn big. Drawn the world
//! map's way: every cell worked out on the CPU, then the graphics card
//! (worldmap.wgsl) or the CPU (worldmap/cpu.rs) turns the same cells into
//! pixels, over a soft glow (worldmap/glow.rs).
//!
//!   ?text=the-20-light (writing.rs `decode`)   ?font=big|larry|colossal|shadow|black|italic|brush|line|mono
//!   ?tint=moon|pink|teal|red|green             ?written=1 (already there, not written now)
//!   ?place=left|center (none: a little right of center, clear of the icons)

mod ascii;
mod letters;
mod writing;

use super::worldmap::{cell_texture, cpu, glow};
use super::{Device, Look, Opts, Out, Painter, Target, night};
use crate::cpu::Frame;
use crate::gpu::{Dims, FULL, FontSize, Gpu, Layers, PassSpec};
use crate::noise::{smooth, vn};
use writing::{Font, Grid, Spot, Writing};

type Rgb = [f32; 3];

/// The characters by how much ink each has
const GLYPHS: &str = ".':;+=*#%@";
/// What is written when nothing was typed (words.js DEFAULT)
const DEFAULT: &str = "the light\nthat\nstays";
/// How long the words stand before they are written again, and how long they
/// take to break up, seconds of scene time (it stops while nobody can see it)
const HOLD: f64 = 600.0;
const FADE: f64 = 9.0;
/// How long a message takes to run along the writing, seconds
const RUN: f32 = 3.6;
/// How strongly a big character glows
const BIG_GLOW: f32 = 0.3;
/// Apps that share a letter (more of them than letters) take turns, seconds each
const TURN: f64 = 4.0;

/// palettes.js WORDS: the ink where it is dim, lit, and brightest
struct Palette {
    deep: Rgb,
    ink: Rgb,
    hot: Rgb,
}

fn palette(opts: &Opts) -> Palette {
    match opts.get("tint").map_or("", String::as_str) {
        "moon" => Palette { deep: [0.149, 0.22, 0.431], ink: [0.588, 0.706, 0.961], hot: [0.933, 0.957, 1.0] },
        "pink" => Palette { deep: [0.361, 0.157, 0.745], ink: [0.941, 0.431, 0.804], hot: [1.0, 0.871, 0.949] },
        "teal" => Palette { deep: [0.031, 0.29, 0.471], ink: [0.157, 0.804, 0.804], hot: [0.843, 1.0, 0.965] },
        "red" => Palette { deep: [0.471, 0.055, 0.078], ink: [0.98, 0.314, 0.188], hot: [1.0, 0.863, 0.745] },
        "green" => Palette { deep: [0.071, 0.361, 0.227], ink: [0.2, 1.0, 0.6], hot: [0.882, 1.0, 0.941] },
        // the default: gold, by candlelight
        _ => Palette { deep: [0.431, 0.18, 0.039], ink: [0.98, 0.659, 0.243], hot: [1.0, 0.933, 0.784] },
    }
}

fn mix3(a: Rgb, b: Rgb, f: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f]
}

enum Draws {
    Gpu { layers: Layers, cells: wgpu::Texture, glow: wgpu::Texture },
    Cpu(cpu::Draw),
}

/// A letter lit by a waiting app: how much, its colour, and the app
struct Lamp {
    lit: f32,
    colour: Rgb,
    source: Option<String>,
}

pub struct Words {
    g: Grid,
    pal: Palette,
    text: String,
    font: Font,
    spot: Spot,
    writing: Writing,
    /// letters made of characters: laid out once, for the grid made for them
    laid: Option<writing::Laid>,
    /// which writing of it this is: each one's brush strokes differ a little
    seed: i32,
    /// the scene time this writing began; None before the first frame
    begun: Option<f64>,
    /// the words are there from the start: a still, a picture in Settings, or
    /// the walls coming back
    written: bool,
    /// what goes to the screen: per cell red, green, blue and the glyph's slot (0 blank)
    cell: Vec<u8>,
    /// the glow behind the characters: the light itself, a tight and a wide blur of it
    tight: Vec<glow::Px>,
    wide: Vec<glow::Px>,
    spare: Vec<glow::Px>,
    /// the waiting app the cursor is resting on, since when (its letter dims)
    resting: Option<(String, f64)>,
    draws: Draws,
}

pub fn words(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    Box::new(Words::new(Some(gpu), to, opts))
}
/// The same drawn on the CPU
pub fn words_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(Box::new(Words::new(None, to, opts)))
}

impl Words {
    fn new(gpu: Device, to: Target, opts: &Opts) -> Words {
        let (w, h) = (to.px_w as f32 / to.dpr, to.px_h as f32 / to.dpr);
        let font = Font::named(opts.get("font").map_or("", String::as_str));
        let mut text = opts.get("text").map(|t| writing::decode(t)).unwrap_or_default();
        if writing::lines(&text, font, h > w).is_empty() {
            // nothing typed, or nothing this font can write: never an empty screen
            text = DEFAULT.into();
        }
        let laid = writing::lay(&text, font, w, h);
        // fine characters go by the shorter side, so a tall screen's aren't huge
        let (px, line) = laid.as_ref().map_or(((w.min(h) / 120.0).round().clamp(5.0, 14.0), 1.15), |l| (l.px, l.line));
        let dims = Dims::new(to.px_w, to.px_h, to.dpr, FontSize { rows: 120.0, min: px, max: px, line });
        let glyphs = laid.as_ref().map_or(GLYPHS, |l| l.glyphs.as_str());
        let g = Grid { cols: dims.cols as usize, rows: dims.rows as usize, cw: dims.cw, ch: dims.ch, w: dims.w, h: dims.h };
        let n = g.cols * g.rows;
        let draws = match gpu {
            Some(gpu) => {
                let cells = cell_texture(gpu, &dims, wgpu::TextureFormat::Rgba8Unorm);
                let glow = cell_texture(gpu, &dims, FULL);
                // the world map's picture: crisp characters over a soft glow (and no city halos)
                let parts = [include_str!("../common.wgsl"), "const DIRECT = true;\nconst BYTES = true;\nconst SOFT = false;\nconst CRT = false;\n", include_str!("../night.wgsl"), include_str!("worldmap.wgsl")];
                let passes = [PassSpec { entry: "fs_map", uniform: true, out: &[], ins: &[(1, 0), (3, 1)], atlas: Some(2), sampler: None }];
                let views = vec![cells.create_view(&Default::default()), glow.create_view(&Default::default())];
                Draws::Gpu { layers: Layers::new(gpu, to.format, dims, "words", &parts, glyphs, &[], views, &passes, night::X_LEN), cells, glow }
            }
            None => Draws::Cpu(cpu::Draw::new(&dims, glyphs)),
        };
        let seed = 7;
        let spot = Spot::named(opts.get("place").map_or("", String::as_str));
        let writing = match &laid {
            Some(laid) => writing::place(laid, spot, g),
            None => writing::write(&text, font, spot, g, seed),
        };
        Words {
            g,
            pal: palette(opts),
            text,
            font,
            spot,
            writing,
            laid,
            seed,
            begun: None,
            written: opts.contains_key("still") || opts.get("written").is_some_and(|w| w == "1"),
            cell: vec![0; n * 4],
            tight: vec![[0.0; 4]; n],
            wide: vec![[0.0; 4]; n],
            spare: Vec::new(),
            resting: None,
            draws,
        }
    }

    /// Seconds since this writing began; starts the next one once it has broken up
    fn age(&mut self, t: f64) -> f64 {
        // reduce motion holds the scene's clock at its start: the words are simply there
        if crate::motion::reduced() {
            return self.writing.dur as f64 + 30.0;
        }
        let there = if self.written { self.writing.dur as f64 + 30.0 } else { 0.0 };
        let begun = *self.begun.get_or_insert(t - there);
        let age = t - begun;
        if age <= self.writing.dur as f64 + HOLD + FADE {
            return age.max(0.0);
        }
        // (letters made of characters come out the same each time)
        if self.laid.is_none() {
            self.seed += 1;
            self.writing = writing::write(&self.text, self.font, self.spot, self.g, self.seed);
        }
        self.begun = Some(t);
        0.0
    }

    /// What lights each letter: the waiting apps, and the ones just seen, fading
    fn lamps(&self, look: &Look) -> Vec<Lamp> {
        let (now, apps, order) = (look.now, look.apps, &self.writing.lamps);
        let mut out: Vec<Lamp> = order.iter().map(|_| Lamp { lit: 0.0, colour: [0.0; 3], source: None }).collect();
        if order.is_empty() {
            return out;
        }
        for l in &apps.leaving {
            let lamp = &mut out[order[l.i % order.len()] as usize];
            (lamp.lit, lamp.colour) = (0.4 * apps.left(l, now), l.colour);
        }
        for a in &apps.waiting {
            // more apps than letters: the ones on the same letter take turns
            let place = a.i % order.len();
            let mut sharing: Vec<usize> = apps.waiting.iter().map(|w| w.i).filter(|i| i % order.len() == place).collect();
            sharing.sort_unstable();
            if sharing[(now / TURN).max(0.0) as usize % sharing.len()] != a.i {
                continue;
            }
            // the cursor resting on it dims it, as it is being seen
            let rest = match &self.resting {
                Some((s, since)) if *s == a.source => ((now - since) / 0.8).min(1.0) as f32,
                _ => 0.0,
            };
            let lit = apps.lit(a, now) * (1.0 - 0.6 * rest);
            out[order[place] as usize] = Lamp { lit, colour: a.colour, source: Some(a.source.clone()) };
        }
        out
    }

    /// The waiting app whose letter the cursor is on, or just beside
    fn over(&self, look: &Look, lamps: &[Lamp]) -> Option<String> {
        let (mx, my) = look.cursor?;
        // fine characters need more of them around the letter than big ones
        let (across, down) = if self.laid.is_some() { (1.5, 1.2) } else { (3.0, 2.0) };
        let near = |c: &&writing::Ink| {
            let (x, y) = ((c.i as usize % self.g.cols) as f32 + 0.5, (c.i as usize / self.g.cols) as f32 + 0.5);
            (x * self.g.cw - mx).abs() <= across * self.g.cw && (y * self.g.ch - my).abs() <= down * self.g.ch
        };
        self.writing.cells.iter().filter(near).find_map(|c| lamps[c.letter as usize].source.clone())
    }

    /// Light every inked cell: its character, its colour, and what it gives the glow
    fn light(&mut self, look: &Look, age: f64, lamps: &[Lamp]) {
        let (g, t, now) = (self.g, look.t, look.now);
        self.cell.fill(0);
        self.tight.fill([0.0; 4]);
        let age = age as f32;
        let gone = smooth(0.0, 1.0, (age - self.writing.dur - HOLD as f32) / FADE as f32);
        let flash = look.apps.flash(now);
        // the candle: a pool of light drifting slowly over the words, its flame unsteady
        let (mid, half) = (self.writing.mid, self.writing.half);
        // letters made of characters: no ink to break up, so a wider pool and a lower floor
        let big = self.laid.is_some();
        let reach = if big { (0.6 * half[0] / g.h).clamp(0.36, 0.6) } else { (0.55 * half[0] / g.h).clamp(0.33, 0.55) } * g.h;
        let (floor, pool) = if big { (0.2, 0.8) } else { (0.3, 0.9) };
        let cx = mid[0] + (0.12 * g.h + 0.72 * half[0]) * (t * 0.045 + 0.4).sin() as f32;
        let cy = mid[1] + 0.75 * half[1] * (t * 0.067 + 1.4).sin() as f32;
        // (the noise's place wrapped, so it keeps its precision after days)
        let flame = |speed: f64, row: f32| vn((t * speed % 100_000.0) as f32, row, 0) - 0.5;
        let flicker = 1.0 + 0.05 * flame(1.7, 3.0) + 0.04 * flame(4.3, 8.0);
        let (mut x0, mut y0, mut x1, mut y1) = (g.cols, g.rows, 0, 0);
        for c in &self.writing.cells {
            let since = age - c.at;
            let lamp = &lamps[c.letter as usize];
            let lamp_on = lamp.lit > 0.01;
            // a waiting app's letter stays, written or not
            if (since < 0.0 || c.dice < gone) && !lamp_on {
                continue;
            }
            let (col, row) = (c.i as usize % g.cols, c.i as usize / g.cols);
            // wet ink is hot, and cools
            let hot = if since < 0.0 { 0.0 } else { 0.85 * (-since / 1.1).exp() + 0.32 * (-since / 7.0).exp() };
            let (dx, dy) = ((col as f32 + 0.5) * g.cw - cx, (row as f32 + 0.5) * g.ch - cy);
            let mut l = floor + pool * flicker * (-(dx * dx + dy * dy) / (reach * reach)).exp() + hot;
            l *= 1.0 - 0.65 * gone;
            let (mut tint, mut colour) = (0.0, [0.0; 3]);
            if lamp_on {
                l = l.max(1.05 * lamp.lit);
                (tint, colour) = (lamp.lit.min(1.0), lamp.colour);
            }
            for m in &look.apps.messages {
                let s = (now - m.t0) as f32 - RUN * c.o;
                if s < 0.0 || lamp.lit > 0.3 {
                    continue;
                }
                let k = smooth(0.0, 0.25, s) * (-(s / m.tau as f32).powf(1.5)).exp();
                l += 0.55 * k * (-s / 1.6).exp() + 0.18 * k;
                if k > tint {
                    (tint, colour) = (k, m.colour);
                }
            }
            let v = c.ink * l * (1.0 + 0.55 * flash);
            if v < 0.035 {
                continue;
            }
            // two tones by how lit it is, and white where it is hottest
            let (white, lit) = if big { (smooth(0.8, 1.5, v), smooth(0.12, 0.75, v)) } else { (smooth(0.72, 1.6, v), smooth(0.08, 0.5, v)) };
            let mut rgb = mix3(mix3(self.pal.deep, self.pal.ink, lit), self.pal.hot, white);
            rgb = mix3(rgb, mix3(colour, [1.0; 3], 0.35 * white), (tint * 1.15).min(1.0));
            let s = if big { (0.38 + 0.75 * v).min(1.0) } else { 0.48 + 0.72 * (v * 1.15).min(1.0) };
            rgb = rgb.map(|x| (x * s).min(1.0));
            let most = GLYPHS.len() as f32;
            let slot = ((v * 1.1).min(1.0).powf(0.85) * most + 0.15 + 0.9 * c.dice).floor().clamp(1.0, most);
            let i = c.i as usize;
            let byte = |x: f32| (x * 255.0).round() as u8;
            self.cell[i * 4..i * 4 + 4].copy_from_slice(&[byte(rgb[0]), byte(rgb[1]), byte(rgb[2]), if c.slot > 0 { c.slot } else { slot as u8 }]);
            // (a big character's glow: its light over the share of the cell it covers)
            let q = if big { BIG_GLOW * if self.font == Font::Shadow { 1.6 } else { 1.0 } } else { (v * v * 1.1 + 0.5 * hot * c.ink).min(1.6) };
            self.tight[i] = [(rgb[0] * q).min(1.0), (rgb[1] * q).min(1.0), (rgb[2] * q).min(1.0), 0.0];
            (x0, y0, x1, y1) = (x0.min(col), y0.min(row), x1.max(col + 1), y1.max(row + 1));
        }
        // the glow: 0.9 of a row and 5 rows wide (in px: a cell is narrower than tall)
        self.wide.copy_from_slice(&self.tight);
        if x1 > x0 {
            let spread = if big { [0.35, 1.1] } else { [0.9, 5.0] };
            for (px, rows) in [(&mut self.tight, spread[0]), (&mut self.wide, spread[1])] {
                let (sx, sy) = (rows * g.ch / g.cw, rows);
                let (rx, ry) = (glow::reach(sx), glow::reach(sy));
                let part = glow::Part { x0: x0.saturating_sub(rx), y0: y0.saturating_sub(ry), x1: (x1 + rx).min(g.cols), y1: (y1 + ry).min(g.rows) };
                glow::blur(px, &mut self.spare, g.cols, part, sx, sy);
            }
        }
        for (a, b) in self.tight.iter_mut().zip(&self.wide) {
            *a = [0.26 * a[0] + 0.3 * b[0], 0.26 * a[1] + 0.3 * b[1], 0.26 * a[2] + 0.3 * b[2], 0.0];
        }
    }

    fn frame(&mut self, out: &mut Out, look: &Look) -> Option<String> {
        let age = self.age(look.t);
        let over = self.over(look, &self.lamps(look));
        match (&over, &self.resting) {
            (Some(s), Some((r, _))) if s == r => {}
            (Some(s), _) => self.resting = Some((s.clone(), look.now)),
            (None, _) => self.resting = None,
        }
        let lamps = self.lamps(look);
        self.light(look, age, &lamps);
        let g = self.g;
        match (&mut self.draws, out) {
            (Draws::Gpu { layers, cells, glow }, Out::Gpu(gpu, target)) => {
                let size = wgpu::Extent3d { width: g.cols as u32, height: g.rows as u32, depth_or_array_layers: 1 };
                let rows_of = |bytes: usize| wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some((g.cols * bytes) as u32), rows_per_image: None };
                gpu.queue.write_texture(cells.as_image_copy(), &self.cell, rows_of(4), size);
                gpu.queue.write_texture(glow.as_image_copy(), bytemuck::cast_slice(&self.tight), rows_of(16), size);
                // no halos (worldmap.wgsl's city lights)
                layers.draw(gpu, target, look.t as f32, 0.0, 0.0, &[[0.0; 4]]);
            }
            (Draws::Cpu(draw), Out::Cpu(frame)) => draw.draw(frame, &self.cell, &self.tight, &[], [0.0; 3]),
            _ => {}
        }
        over
    }
}

impl Painter for Words {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        self.frame(&mut Out::Gpu(gpu, target), look)
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        self.frame(&mut Out::Cpu(frame), look)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{Apps, Reaction};

    fn painter(opts: &[(&str, &str)]) -> Words {
        crate::motion::force(false); // (written, not simply there)
        let opts = opts.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        Words::new(None, Target { format: wgpu::TextureFormat::Rgba8Unorm, px_w: 960, px_h: 540, dpr: 1.0 }, &opts)
    }
    /// How many cells show a character at scene time t
    fn shown(p: &mut Words, apps: &Apps, t: f64) -> usize {
        let age = p.age(t);
        let look = Look { t, now: t - 20.0, apps, cursor: None };
        let lamps = p.lamps(&look);
        p.light(&look, age, &lamps);
        p.cell.chunks(4).filter(|c| c[3] > 0).count()
    }

    #[test]
    fn written_once_then_again_after_ten_minutes() {
        let apps = Apps::default();
        let mut p = painter(&[("font", "black")]);
        let dur = p.writing.dur as f64;
        assert!(dur > 3.0 && dur < 16.0, "{dur}");
        assert!(shown(&mut p, &apps, 20.0) < 20);
        let half = shown(&mut p, &apps, 20.0 + dur / 2.0);
        let all = shown(&mut p, &apps, 20.0 + dur + 5.0);
        assert!(half * 4 > all && half * 4 < all * 3, "{half} of {all}");
        // it stands for ten minutes
        assert!(shown(&mut p, &apps, 20.0 + dur + 590.0) * 10 > all * 8);
        assert!(shown(&mut p, &apps, 20.0 + dur + HOLD + FADE - 0.2) * 5 < all);
        assert!(shown(&mut p, &apps, 20.0 + dur + HOLD + FADE + 0.1) < 20);
        assert!(shown(&mut p, &apps, 20.0 + 2.0 * dur + HOLD + FADE + 5.0) * 10 > all * 8);
    }

    #[test]
    fn letters_made_of_characters_are_written_again_too() {
        let apps = Apps::default();
        let mut p = painter(&[]);
        let (dur, all) = (p.writing.dur as f64, p.writing.cells.len());
        assert!(all > 100 && shown(&mut p, &apps, 20.0) < 3);
        let half = shown(&mut p, &apps, 20.0 + dur / 2.0);
        assert!(half * 3 > all && half * 3 < all * 2, "{half} of {all}");
        assert_eq!(shown(&mut p, &apps, 20.0 + dur + 1.0), all);
        assert!(shown(&mut p, &apps, 20.0 + dur + HOLD + FADE + 0.05) < 3);
        assert_eq!(shown(&mut p, &apps, 20.0 + 2.0 * dur + HOLD + FADE + 1.0), all);
    }

    #[test]
    fn the_words_stand_where_asked() {
        for font in ["", "shadow", "black", "mono"] {
            // where the ink starts and ends, as shares of the width
            let ends = |place: &str| {
                let p = painter(&[("font", font), ("place", place), ("text", "hi")]);
                let cols = p.writing.cells.iter().map(|c| c.i as usize % p.g.cols);
                (cols.clone().min().unwrap() as f32 / p.g.cols as f32, (cols.max().unwrap() + 1) as f32 / p.g.cols as f32)
            };
            let (left, centre, clear) = (ends("left"), ends("center"), ends(""));
            assert!((left.0 - 0.06).abs() < 0.03, "{font}: {left:?}");
            assert!(((centre.0 + centre.1) / 2.0 - 0.5).abs() < 0.03, "{font}: {centre:?}");
            assert!(clear.0 > centre.0, "{font}: {clear:?}");
        }
    }

    #[test]
    fn already_there_when_asked() {
        for o in [("still", "1"), ("written", "1")] {
            let mut p = painter(&[o, ("font", "black")]);
            assert!(shown(&mut p, &Apps::default(), 20.0) > 200, "{o:?}");
        }
    }

    #[test]
    fn nothing_typed_shows_the_default() {
        for text in ["", "-a-", "-65e5--672c-"] {
            assert_eq!(painter(&[("text", text)]).text, DEFAULT, "{text:?}");
        }
        assert_eq!(painter(&[("text", "hi")]).text, "hi");
    }

    #[test]
    fn more_apps_than_letters_take_turns() {
        let mut apps = Apps::default();
        apps.on(Reaction::Lanterns(["a", "b", "c", "d", "e"].iter().map(|s| (s.to_string(), [200, 80, 40])).collect()), 0.0);
        let p = painter(&[("text", "hi"), ("written", "1")]);
        let mut seen = std::collections::BTreeSet::new();
        for k in 0..40 {
            let now = 5.0 + k as f64;
            for l in p.lamps(&Look { t: 20.0 + now, now, apps: &apps, cursor: None }) {
                seen.extend(l.source);
            }
        }
        assert_eq!(seen.len(), 5, "{seen:?}");
    }
}
