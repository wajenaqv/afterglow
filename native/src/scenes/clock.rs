//! The clock wallpaper (src/wallpapers/clock.js): the time, big and centred,
//! in one of its styles, the date under it, and a glowing dot per waiting app
//! (rest the cursor on one: seen).
//!
//! Here: what the styles share (the dots), and the default style, heywajih
//! (heyclock.js): HH:MM drawn the way the heywajih logo is. The digits (a 5x7
//! pixel font, each font pixel 3 characters by 2 rows) become a density map:
//! solid inside, lighter at the edges. Each cell keeps one character from the
//! logo's ramp and only rarely changes it, rows fade from the logo's top
//! colour to its bottom colour, and a soft light sweep passes every 7 seconds.
//! When the minute changes, only the cells that differ scramble, left to
//! right. Characters near the moving cursor scramble into glitch glyphs.
//! A message starts a sweep in the app's colour and tints the digits; a flash
//! lights every cell for a moment.

use super::clockstyles;
use super::clocktime::{self, BRAND, BRAND_DIM, Moment};
use super::sprites::{Corner, Kept, Layer, Sprite, Sprites};
use super::{Device, Look, Opts, Out, Painter, Target};
use crate::cpu::Frame;
use crate::apps::{Apps, Fresh};
use crate::gpu::{Dims, FONT_BOLD, FONT_REGULAR, Gpu};
use crate::noise::{Seeded, hash};
// (sorted maps and sets, not hash ones: the cells are visited, and roll their
// dice, in the same order every run, so the clock draws the same each time)
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

pub type Rgb = [f64; 3];
pub fn mix(a: Rgb, b: Rgb, k: f64) -> Rgb {
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k]
}
/// A 0..255 colour as a sprite's, with its alpha
pub fn col(c: Rgb, a: f64) -> [f32; 4] {
    [(c[0].round() / 255.0) as f32, (c[1].round() / 255.0) as f32, (c[2].round() / 255.0) as f32, a as f32]
}

pub fn clock(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    // anything unknown is heywajih, the default
    match opts.get("style").map(String::as_str) {
        Some(style @ ("tube" | "jelly" | "eclipse")) => super::glowclock::glow_clock(Some(gpu), to, opts, style),
        Some(style @ ("radar" | "scope")) => super::crtclock::crt_clock(Some(gpu), to, opts, style),
        // (their names before)
        Some("phosphor") => super::glowclock::glow_clock(Some(gpu), to, opts, "tube"),
        Some("light") => super::glowclock::glow_clock(Some(gpu), to, opts, "jelly"),
        // every style made of text (the wallpaper offers some; the rest still work when asked for)
        Some(style) if style != "heywajih" && clockstyles::STYLES.contains(&style) => text_clock(to, opts, style),
        _ => hey_clock(Some(gpu), to, opts),
    }
}

/// The same drawn on the CPU
pub fn clock_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    match opts.get("style").map(String::as_str) {
        Some(style @ ("radar" | "scope")) => Some(super::crtclock::crt_clock(None, to, opts, style)),
        Some(style @ ("tube" | "jelly" | "eclipse")) => Some(super::glowclock::glow_clock(None, to, opts, style)),
        Some("phosphor") => Some(super::glowclock::glow_clock(None, to, opts, "tube")),
        Some("light") => Some(super::glowclock::glow_clock(None, to, opts, "jelly")),
        Some(style) if style != "heywajih" && clockstyles::STYLES.contains(&style) => Some(text_clock(to, opts, style)),
        _ => Some(hey_clock(None, to, opts)),
    }
}

// ---- waiting apps: a glowing dot each, in a row under the clock ----

#[derive(Default)]
pub struct Dots {
    /// the dot the cursor is on, and since when
    over: Option<(String, f64)>,
}

impl Dots {
    /// The dots as triangles, centred on (cx, y) CSS px with `em` the text size
    /// there, and the app whose dot the cursor is on
    pub fn lay(&mut self, apps: &Apps, now: f64, cx: f64, y: f64, em: f64, cursor: Option<(f32, f32)>) -> (Vec<Corner>, Option<String>) {
        let n = apps.waiting.len();
        let reach = (em * 1.05).max(13.0);
        let place = |j: usize| cx + (j as f64 - (n as f64 - 1.0) / 2.0) * 2.2 * em;
        let hit = cursor.and_then(|(x, yy)| (0..n).find(|&j| (x as f64 - place(j)).hypot(yy as f64 - y) < reach)).map(|j| apps.waiting[j].source.clone());
        // resting on a dot drains it
        match (&hit, &self.over) {
            (Some(h), Some((o, _))) if h == o => {}
            (Some(h), _) => self.over = Some((h.clone(), now)),
            (None, _) => self.over = None,
        }
        let mut out = Vec::new();
        for (j, w) in apps.waiting.iter().enumerate() {
            let rest = self.over.as_ref().filter(|(o, _)| *o == w.source).map_or(0.0, |(_, since)| now - since);
            let (shrink, fade) = ((rest / 0.8).min(1.0), (rest / 0.5).min(1.0));
            // breathing, each a little after the one before; it appears over half a second
            let breath = 0.72 + 0.28 * (0.5 - 0.5 * (TAU * (now + 1.4 * w.i as f64) / 4.5).cos());
            let op = if rest > 0.0 { 1.0 - 0.65 * fade } else { breath } * ((now - w.born) / 0.5).clamp(0.0, 1.0);
            let c = [w.colour[0] as f64, w.colour[1] as f64, w.colour[2] as f64];
            let (x, scale) = (place(j), 1.0 - 0.55 * shrink);
            let corner = |r: f64, a: f64, alpha: f64| Corner { p: [(x + r * a.cos()) as f32, (y + r * a.sin()) as f32], col: [(c[0] * alpha) as f32, (c[1] * alpha) as f32, (c[2] * alpha) as f32, alpha as f32] };
            // rings from the middle out: (radius, alpha) pairs; the halo, then the dot itself on top
            let halo = op * (1.0 - shrink);
            let reach = 1.0 - 0.6 * shrink;
            let rings: [&[(f64, f64)]; 2] = [
                &[(0.0, 0.46 * halo), (0.725 * em * reach, 0.15 * halo), (1.336 * em * reach, 0.0)],
                &[(0.0, op), (0.25 * em * scale - 0.5, op), (0.25 * em * scale + 0.5, 0.0)],
            ];
            const SEGS: usize = 24;
            for ring in rings {
                for pair in ring.windows(2) {
                    let ((r0, a0), (r1, a1)) = (pair[0], pair[1]);
                    for k in 0..SEGS {
                        let (t0, t1) = (k as f64 / SEGS as f64 * TAU, (k + 1) as f64 / SEGS as f64 * TAU);
                        out.extend([corner(r0, t0, a0), corner(r1, t0, a1), corner(r1, t1, a1)]);
                        if r0 > 0.0 {
                            out.extend([corner(r0, t0, a0), corner(r1, t1, a1), corner(r0, t1, a0)]);
                        }
                    }
                }
            }
        }
        (out, hit)
    }
}

/// heywajih.com's CRT layer over everything: faint scanlines and a vignette
pub fn crt_layer(w: f64, h: f64) -> Vec<Corner> {
    let mut out = Vec::new();
    let flat = |x: f64, y: f64, c: f64, a: f64| Corner { p: [x as f32, y as f32], col: [(c * a) as f32, (c * a) as f32, (c * a) as f32, a as f32] };
    // one CSS px in three a touch lighter
    let mut y = 0.0;
    while y < h {
        out.extend([flat(0.0, y, 1.0, 0.03), flat(w, y, 1.0, 0.03), flat(0.0, y + 1.0, 1.0, 0.03), flat(0.0, y + 1.0, 1.0, 0.03), flat(w, y, 1.0, 0.03), flat(w, y + 1.0, 1.0, 0.03)]);
        y += 3.0;
    }
    // the corners darkened: nothing to 0.6 of the way to a corner, 0.65 black at the corner
    let (rx, ry) = (w / 2.0 * 2f64.sqrt(), h / 2.0 * 2f64.sqrt());
    const SEGS: usize = 64;
    for k in 0..SEGS {
        let (a0, a1) = (k as f64 / SEGS as f64 * TAU, (k + 1) as f64 / SEGS as f64 * TAU);
        let at = |r: f64, a: f64, alpha: f64| flat(w / 2.0 + rx * r * a.cos(), h / 2.0 + ry * r * a.sin(), 0.0, alpha);
        out.extend([at(0.6, a0, 0.0), at(1.0, a0, 0.65), at(1.0, a1, 0.65), at(0.6, a0, 0.0), at(1.0, a1, 0.65), at(0.6, a1, 0.0)]);
    }
    out
}

// ---- heywajih ----

fn font(c: char) -> [&'static str; 7] {
    match c {
        '0' => ["01110", "10001", "10001", "10001", "10001", "10001", "01110"],
        '1' => ["00100", "01100", "00100", "00100", "00100", "00100", "01110"],
        '2' => ["01110", "10001", "00001", "00010", "00100", "01000", "11111"],
        '3' => ["11111", "00010", "00100", "00010", "00001", "10001", "01110"],
        '4' => ["00010", "00110", "01010", "10010", "11111", "00010", "00010"],
        '5' => ["11111", "10000", "11110", "00001", "00001", "10001", "01110"],
        '6' => ["00110", "01000", "10000", "11110", "10001", "10001", "01110"],
        '7' => ["11111", "00001", "00010", "00100", "01000", "01000", "01000"],
        '8' => ["01110", "10001", "10001", "01110", "10001", "10001", "01110"],
        '9' => ["01110", "10001", "10001", "01111", "00001", "00010", "01100"],
        _ => ["0", "0", "1", "0", "1", "0", "0"], // the colon: single-pixel dots
    }
}
// the logo's glyph ramp and density ranges (light, medium, solid)
const RAMP: &str = ".-:!+*=x#%@";
const RANGES: [(u32, u32); 4] = [(0, 0), (1, 4), (3, 7), (4, 9)];
const GLITCH: &str = "!<>-_\\/[]{}=+*^?#%@$&01";
const BLOCK_COLS: f64 = 75.0; // "HH:MM" is 25 font pixels wide, 3 characters each
const BLOCK_ROWS: f64 = 17.0; // 7 font pixels of 2 rows, plus the date line

/// A cell turning into something else when the minute changes
#[derive(Clone, Copy)]
struct Scramble {
    start: f64,
    end: f64,
    d: u32,
}
/// A cell of the digits: its density (1 to 3), its character in the ramp
struct Cell {
    d: u32,
    base: u32,
    scr: Option<Scramble>,
}

struct Colours {
    top: Rgb,
    low: Rgb,
    bright: Rgb,
    dim: Rgb,
    glow: Rgb,
}

struct Layout {
    px_w: usize,
    px_h: usize,
    x0: i64,
    y0: i64,
    width_px: usize,
}

struct HeyClock {
    sprites: Sprites,
    opts: Opts,
    twelve: bool,
    place: String,
    colours: Colours,
    crt: Option<Kept<Corner>>,
    crt_len: u32,
    dice: Seeded,
    layout: Option<Layout>,
    shown: String,
    cells: BTreeMap<usize, Cell>,
    row_cols: Vec<Rgb>,
    // reactions
    fresh: Fresh,
    /// a message: its colour, when (the scene's clock), how long it lasts
    pulse: Option<(Rgb, f64, f64)>,
    sweep_at: f64,
    dots: Dots,
    /// where the cursor was, and when it last moved
    cursor: Option<(f32, f32)>,
    moved: f64,
}

fn hey_clock(gpu: Device, to: Target, opts: &Opts) -> Box<dyn Painter> {
    let (w, h) = (to.px_w as f32 / to.dpr, to.px_h as f32 / to.dpr);
    let size = opts.get("size").and_then(|s| s.parse::<f32>().ok()).unwrap_or(1.0).clamp(0.5, 1.6);
    let share = if w < h { 0.9 } else { 0.6 };
    let by_width = w * share * size / (BLOCK_COLS as f32 * 0.6); // a character is 0.6 em wide
    let by_height = h * 0.8 / BLOCK_ROWS as f32;
    let px = by_width.min(by_height).max(4.0);
    // heywajih's grid: a line is the font's size, a character its real width (not rounded to whole px)
    let (cw, ch) = (px * 0.6, px);
    let dims = Dims { w, h, dpr: to.dpr, font_px: px, cw, ch, cols: (w / cw).ceil() as u32, rows: (h / ch).ceil() as u32, fill: false };
    let glyphs = format!("{RAMP}{GLITCH}abcdefghijklmnopqrstuvwxyz0123456789,·");
    let sprites = Sprites::new(gpu, to, dims, &glyphs, FONT_REGULAR, 6000).with_glow(gpu, to, 6.0);

    // the logo's white-to-green by default (as on the site), or a palette when one is picked
    let solid = opts.get("fill").is_some_and(|f| f == "solid");
    let logo = !opts.contains_key("tint") || opts.get("tint").is_some_and(|t| t == "green" || t.is_empty());
    let [top0, low] = if logo { BRAND } else { clocktime::palette(opts) };
    let top = if solid { mix(top0, low, 0.85) } else { top0 };
    let colours = Colours { top, low: if solid { top } else { low }, bright: [255.0; 3], dim: if logo { BRAND_DIM } else { low.map(|v| v * 0.55) }, glow: low };
    // (a still has no CRT layer, like the web's)
    let crt = (!opts.contains_key("still")).then(|| crt_layer(w as f64, h as f64));
    Box::new(HeyClock {
        crt_len: crt.as_ref().map_or(0, |c| c.len() as u32),
        crt: crt.map(|c| sprites.keep_triangles(gpu, &c)),
        sprites,
        opts: opts.clone(),
        twelve: clocktime::twelve(opts),
        place: clocktime::place(),
        colours,
        dice: Seeded::new(20261205),
        layout: None,
        shown: String::new(),
        cells: BTreeMap::new(),
        row_cols: Vec::new(),
        fresh: Fresh::default(),
        pulse: None,
        sweep_at: 0.0,
        dots: Dots::default(),
        cursor: None,
        moved: -1e9,
    })
}

impl HeyClock {
    /// A whole number from a to b, both included
    fn rand(&mut self, a: u32, b: u32) -> u32 {
        a + (self.dice.next() * (b - a + 1) as f64) as u32
    }
    fn settle(&mut self, d: u32) -> Cell {
        let (a, b) = RANGES[d as usize];
        Cell { d, base: self.rand(a, b), scr: None }
    }
    /// The density map of the text: cell index -> 1, 2 or 3
    fn trace(&self, text: &str, l: &Layout) -> BTreeMap<usize, u32> {
        let cols = self.sprites.dims.cols as i64;
        let mut on = BTreeSet::new();
        let mut ox = 0;
        for c in text.chars() {
            let glyph = font(c);
            for (py, row) in glyph.iter().enumerate() {
                for (px, bit) in row.bytes().enumerate() {
                    if bit != b'1' {
                        continue;
                    }
                    for sy in 0..l.px_h {
                        for sx in 0..l.px_w {
                            on.insert((l.y0 + (py * l.px_h + sy) as i64) * cols + l.x0 + ((ox + px) * l.px_w + sx) as i64);
                        }
                    }
                }
            }
            ox += glyph[0].len() + 1;
        }
        on.iter()
            .filter(|&&k| k >= 0)
            .map(|&k| {
                let inside = on.contains(&(k - 1)) && on.contains(&(k + 1));
                (k as usize, if inside { 3 } else if hash((k % cols) as i32, (k / cols) as i32, 5) < 0.3 { 1 } else { 2 })
            })
            .collect()
    }
}

impl Painter for HeyClock {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        self.frame(&mut Out::Gpu(gpu, target), look)
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        self.frame(&mut Out::Cpu(frame), look)
    }
}

impl HeyClock {
    /// Work out this frame and draw it to `out`. Returns the waiting app under the cursor.
    fn frame(&mut self, out: &mut Out, look: &Look) -> Option<String> {
        let (t, now, apps) = (look.t, look.now, look.apps);
        let still = self.opts.contains_key("still");
        let d = self.sprites.dims;
        let (cols, rows, cw, ch) = (d.cols as usize, d.rows as usize, d.cw as f64, d.ch as f64);
        let moment = Moment::of(&self.opts, t);
        let text = moment.time_text(self.twelve);
        let mut date = moment.long_date();
        if !self.place.is_empty() {
            date += &format!(" · {}", self.place);
        }
        if self.twelve {
            date += &format!(" · {}", moment.period());
        }

        // ---- the digits: laid out, or scrambling into the new minute ----
        let width_px = text.chars().map(|c| font(c)[0].len()).sum::<usize>() + text.chars().count() - 1;
        let (px_w, px_h) = if width_px * 3 > cols { (2, 1) } else { (3, 2) };
        let fits = self.layout.as_ref().is_some_and(|l| l.px_w == px_w && l.width_px == width_px);
        if !fits || (still && text != self.shown) {
            let l = Layout { px_w, px_h, x0: (cols as i64 - (width_px * px_w) as i64).div_euclid(2), y0: (rows as i64 - 7 * px_h as i64).div_euclid(2) - 1, width_px };
            let traced: Vec<(usize, u32)> = self.trace(&text, &l).into_iter().collect();
            self.cells = traced.into_iter().map(|(k, d)| (k, self.settle(d))).collect();
            let n = 7 * px_h;
            self.row_cols = (0..n).map(|i| mix(self.colours.top, self.colours.low, if n == 1 { 0.6 } else { i as f64 / (n - 1) as f64 })).collect();
            self.layout = Some(l);
            self.shown = text.clone();
        } else if text != self.shown {
            // new minute: cells that change scramble one by one, left to right
            let l = self.layout.as_ref().unwrap();
            let (next, x0) = (self.trace(&text, l), l.x0);
            let keys: BTreeSet<usize> = self.cells.keys().chain(next.keys()).copied().collect();
            for k in keys {
                let want = next.get(&k).copied().unwrap_or(0);
                let have = self.cells.get(&k).map_or(0, |c| c.scr.map_or(c.d, |s| s.d));
                if have == want {
                    continue;
                }
                let start = t + ((k % cols) as f64 - x0 as f64) * 0.012 + self.dice.next() * 0.15;
                let scr = Some(Scramble { start, end: start + 0.15 + self.dice.next() * 0.25, d: want });
                self.cells.entry(k).or_insert(Cell { d: 0, base: 0, scr: None }).scr = scr;
            }
            self.shown = text.clone();
        }
        let l = self.layout.as_ref().unwrap();
        let (x0, y0, px_h) = (l.x0, l.y0, l.px_h);

        // ---- reactions ----
        if let Some(m) = self.fresh.messages(apps).last() {
            self.pulse = Some((m.colour.map(|v| v as f64 * 255.0), t, (m.tau + 1.0).max(2.0)));
            self.sweep_at = t;
        }
        let pk = self.pulse.map_or(0.0, |(_, at, life)| (1.0 - (t - at) / life).max(0.0));
        if pk <= 0.0 {
            self.pulse = None;
        }
        let pulse_col = self.pulse.map_or([0.0; 3], |p| p.0);
        let tint = |c: Rgb| if pk > 0.0 { mix(c, pulse_col, 0.65 * pk.powf(1.5)) } else { c };
        let flash = (1.0 - apps.flash_age(now) / 0.35).max(0.0);

        // light sweep: one diagonal pass of 1.6 s every 7 s
        let height = 7 * px_h;
        let span = (l.width_px * l.px_w + height * 2 + 10) as f64;
        let band = (span / 28.0).max(3.0);
        let phase = (t - self.sweep_at).rem_euclid(7.0) / 1.6;
        let wave_pos = if still || phase > 1.0 { -1e4 } else { phase * span - band };
        // hover: strong while the cursor moves, gone a second after it stops
        if look.cursor != self.cursor {
            self.cursor = look.cursor;
            self.moved = now;
        }
        let live = if look.cursor.is_some() && self.opts.get("fx").is_none_or(|f| f != "0") { (1.0 - (now - self.moved) / 0.9).max(0.0) } else { 0.0 };
        let (cx, cy) = look.cursor.map_or((0.0, 0.0), |(x, y)| (x as f64 / cw, y as f64 / ch));

        let ramp: Vec<char> = RAMP.chars().collect();
        let glitch: Vec<char> = GLITCH.chars().collect();
        let (mut under, mut bright, mut glow) = (Vec::<Sprite>::new(), Vec::<Sprite>::new(), Vec::<Sprite>::new());
        let (bright_col, glow_col) = (col(tint(self.colours.bright), 1.0), col(tint(self.colours.glow), 0.45));
        let keys: Vec<usize> = self.cells.keys().copied().collect();
        for k in keys {
            // a scramble that is over settles (or the cell goes)
            if let Some(s) = self.cells[&k].scr.filter(|s| t >= s.end) {
                if s.d == 0 {
                    self.cells.remove(&k);
                    continue;
                }
                let settled = self.settle(s.d);
                self.cells.insert(k, settled);
            }
            let (x, y) = ((k % cols) as f64, (k / cols) as f64);
            let (cell_d, scrambling) = (self.cells[&k].d, self.cells[&k].scr.is_some_and(|s| t >= s.start));
            let mut shine = |sprites: &Sprites, chr: char| {
                bright.push(sprites.on_grid(x as f32, y as f32, chr, bright_col));
                glow.push(sprites.on_grid(x as f32, y as f32, chr, glow_col));
            };
            if scrambling {
                let g = glitch[self.rand(0, glitch.len() as u32 - 1) as usize];
                shine(&self.sprites, g);
                continue;
            }
            if cell_d == 0 {
                continue;
            }
            if !still && self.dice.next() < 0.0015 {
                // idle shimmer
                let (a, b) = RANGES[cell_d as usize];
                let base = self.rand(a, b);
                self.cells.get_mut(&k).unwrap().base = base;
            }
            if live > 0.0 {
                let near = 1.0 - ((x + 0.5 - cx) / 7.0).hypot((y + 0.5 - cy) / 3.5);
                if near > 0.0 && self.dice.next() < near * live * 0.9 {
                    let g = glitch[self.rand(0, glitch.len() as u32 - 1) as usize];
                    shine(&self.sprites, g);
                    continue;
                }
            }
            let wave = (1.0 - (x - x0 as f64 + (y - y0 as f64) * 2.0 - wave_pos).abs() / band).max(0.0);
            let chr = ramp[(self.cells[&k].base as usize + (wave * 2.0).round() as usize).min(ramp.len() - 1)];
            if wave > 0.35 || flash > 0.5 {
                shine(&self.sprites, chr);
            } else {
                let row = (y as i64 - y0) as usize;
                let c = tint(self.row_cols.get(row).copied().unwrap_or(self.colours.low));
                under.push(self.sprites.on_grid(x as f32, y as f32, chr, col(c, 1.0)));
            }
        }
        // the date, quietly underneath, in the same grid
        let ly = y0 + height as i64 + 2;
        let lx = (cols as i64 - date.chars().count() as i64).div_euclid(2);
        for (i, c) in date.chars().enumerate() {
            if c != ' ' && self.sprites.has(c) {
                under.push(self.sprites.on_grid((lx + i as i64) as f32, ly as f32, c, col(self.colours.dim, 1.0)));
            }
        }
        // the waiting apps' dots under it all (the page's text there is 16 px)
        let em = 16.0;
        let bottom = (y0 + height as i64 + 3) as f64 * ch;
        let (dots, over) = self.dots.lay(apps, now, d.w as f64 / 2.0, bottom + 6.0 + 1.9 * em, em, look.cursor);

        let mut layers = vec![Layer::Chars(&under), Layer::Glow(&glow), Layer::Chars(&bright), Layer::Flat(&dots)];
        if let Some(crt) = &self.crt {
            layers.push(Layer::KeptFlat(crt, 0..self.crt_len));
        }
        self.sprites.paint_to(out, Some([0.0; 3]), &layers);
        over
    }
}

// ---- the styles made of text (clockstyles.rs): the time as a block of characters ----

/// Milliseconds on the real clock, for the styles that move
fn epoch_ms() -> f64 {
    super::clocktime::epoch_ms()
}

/// One row's colour, 0..255 (y of n rows); dim cells are faint (clockcolours.js rowColour)
fn row_colour(colours: &[Rgb; 2], y: usize, n: usize, dim: bool, solid: bool) -> Rgb {
    let c = mix(colours[0], colours[1], if solid { 0.85 } else if n > 1 { y as f64 / (n - 1) as f64 } else { 0.55 });
    if dim { c.map(|v| (v * 0.4).round()) } else { c }
}

/// The two sizes of text and where things go, for one size of grid
struct Fit {
    big: Sprites,
    small: Sprites,
    /// the grid's size this was made for
    cols: usize,
    rows: usize,
    /// the block's top-left, a character's width and a line's height, CSS px
    x0: f32,
    y0: f32,
    cw: f32,
    line: f32,
    /// the date's text size, its line's top, and the middle of the dots' row
    em: f32,
    date_y: f32,
    dots_y: f32,
}

struct TextClock {
    to: Target,
    opts: Opts,
    style: String,
    twelve: bool,
    colours: [Rgb; 2],
    solid: bool,
    still: bool,
    fit: Option<Fit>,
    shown: clockstyles::Grid,
    /// the minute turning over: what was shown, and when it started
    turning: Option<(clockstyles::Grid, f64)>,
    minute: String,
    dice: Seeded,
    fresh: Fresh,
    /// a message: its colour (0..255), when, how long it takes to fade
    pulse: Option<(Rgb, f64, f64)>,
    dots: Dots,
}

fn text_clock(to: Target, opts: &Opts, style: &str) -> Box<dyn Painter> {
    Box::new(TextClock {
        to,
        opts: opts.clone(),
        style: style.to_string(),
        twelve: clocktime::twelve(opts),
        colours: clocktime::palette(opts),
        solid: opts.get("fill").is_some_and(|f| f == "solid"),
        still: opts.contains_key("still"),
        fit: None,
        shown: Vec::new(),
        turning: None,
        minute: String::new(),
        dice: Seeded::new(4711),
        fresh: Fresh::default(),
        pulse: None,
        dots: Dots::default(),
    })
}

impl TextClock {
    /// Size the text for a grid of cols x rows: the block takes about 55% of
    /// the width (85% on a portrait screen), times ?size, at most 45% of the height
    fn fit(&self, gpu: Device, cols: usize, rows: usize) -> Fit {
        let to = self.to;
        let (w, h) = (to.px_w as f32 / to.dpr, to.px_h as f32 / to.dpr);
        let size = self.opts.get("size").and_then(|s| s.parse::<f32>().ok()).unwrap_or(1.0).clamp(0.5, 1.6);
        let share = if h > w { 0.85 } else { 0.55 };
        let px = (w * share * size / (cols as f32 * 6.0)).min(h * 0.45 * size / (rows as f32 * 10.5)) * 10.0;
        let (cw, line) = (px * 0.6, px * 1.05);
        let em = (px * 1.1).clamp(12.0, 28.0);
        // a page puts a line's text lower in its line than a canvas does (the
        // font's own ascent and descent are 1.32 em together, centred in the line)
        let lower = |line_height: f32| line_height / 2.0 - 0.4127;
        let (x0, y0, date_y, dots_y) = if self.still {
            // "save a still" has its own layout (clock.js still())
            let y0 = (h - (rows as f32 * line + em * 2.6)) / 2.0;
            ((w - cols as f32 * cw) / 2.0, y0, y0 + rows as f32 * line + em * 1.4, 0.0)
        } else {
            let top = (h - (rows as f32 * line + 5.1 * em)) / 2.0;
            let date = top + rows as f32 * line + 1.4 * em;
            ((w - cols as f32 * cw) / 2.0, top + lower(1.05) * px, date + lower(1.2) * em, date + 1.2 * em + 1.3 * em + 0.6 * em)
        };
        // only the characters a style can show (the plain time is hundreds of px tall)
        let glyphs: String = match self.style.as_str() {
            "text" => "0123456789:.-=+*#%@".to_string(),
            "words" => "abcdefghijklmnopqrstuvwxyz'.:-=+*#%@".to_string(),
            _ => (33u8..=126).map(|b| b as char).collect(),
        };
        let dims = |font_px: f32, cw: f32, ch: f32| Dims { w, h, dpr: to.dpr, font_px, cw, ch, cols: (w / cw).ceil() as u32, rows: (h / ch).ceil() as u32, fill: false };
        let font = if clockstyles::bold(&self.style) { FONT_BOLD } else { FONT_REGULAR };
        let big = Sprites::new(gpu, to, dims(px, cw, line), &glyphs, font, 8000).with_glow_as(gpu, to, (px * 0.9).max(6.0), self.still);
        let small = Sprites::new(gpu, to, dims(em, em * 0.6, em * 1.2), "abcdefghijklmnopqrstuvwxyz0123456789,·", FONT_REGULAR, 200);
        Fit { big, small, cols, rows, x0, y0, cw, line, em, date_y, dots_y }
    }
}

impl Painter for TextClock {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        self.frame(&mut Out::Gpu(gpu, target), look)
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        self.frame(&mut Out::Cpu(frame), look)
    }
}

impl TextClock {
    /// Work out this frame and draw it to `out`. Returns the waiting app under the cursor.
    fn frame(&mut self, out: &mut Out, look: &Look) -> Option<String> {
        let (t, now, apps) = (look.t, look.now, look.apps);
        let moment = Moment::of(&self.opts, t);
        let text = moment.time_text(self.twelve);
        let now_ms = if self.still { (moment.hour * 3600 + moment.minute * 60) as f64 * 1000.0 } else { epoch_ms() };
        let moving = clockstyles::every(&self.style) > 0.0;

        // ---- the cells: the time's own, or scrambling into a new minute ----
        if text != self.minute || moving {
            let cells = clockstyles::clock_grid(&self.style, &text, now_ms, &moment, self.twelve);
            let resized = self.shown.len() != cells.len() || self.shown.first().map(Vec::len) != cells.first().map(Vec::len);
            // (scrambling would hide what a moving style is doing anyway)
            if text != self.minute && !resized && !moving && !self.still && !self.shown.is_empty() {
                self.turning = Some((std::mem::take(&mut self.shown), now));
            }
            self.shown = cells;
            self.minute = text;
        }
        let (rows, cols) = (self.shown.len(), self.shown.iter().map(Vec::len).max().unwrap_or(0));
        if !self.fit.as_ref().is_some_and(|f| f.cols == cols && f.rows == rows) {
            self.fit = Some(self.fit(out.gpu(), cols, rows));
        }
        // the changed characters scramble into place, left to right, over 0.9 s
        const NOISE: &[u8] = b".:-=+*#%@";
        let mut cells = self.shown.clone();
        if let Some((from, t0)) = &self.turning {
            let p = (now - t0) / 0.9;
            if p >= 1.25 {
                self.turning = None;
            } else {
                for (r, row) in cells.iter_mut().enumerate() {
                    for (c, cell) in row.iter_mut().enumerate() {
                        let old = from.get(r).and_then(|row| row.get(c)).copied().unwrap_or((' ', false));
                        let settle = c as f64 / cols.max(1) as f64;
                        if old == *cell || p > settle + 0.25 {
                            continue;
                        }
                        *cell = if p < settle {
                            old
                        } else if cell.0 == ' ' && self.dice.next() < 0.5 {
                            (' ', false)
                        } else {
                            (NOISE[(self.dice.next() * NOISE.len() as f64) as usize] as char, cell.1)
                        };
                    }
                }
            }
        }

        // ---- reactions: the glow swells in the app's colour; a flash brightens ----
        if let Some(m) = self.fresh.messages(apps).last() {
            self.pulse = Some((m.colour.map(|v| v as f64 * 255.0), now, m.tau.max(0.5)));
        }
        let fall = |p: f64| (1.0 - p.clamp(0.0, 1.0)).powi(2);
        let pulse = self.pulse.map_or(0.0, |(_, at, fade)| if now - at < 0.3 { 1.0 } else { fall((now - at - 0.3) / fade) });
        if pulse <= 0.0 {
            self.pulse = None;
        }
        let flash_age = apps.flash_age(now);
        let flash = if flash_age < 0.12 { 1.0 } else { fall((flash_age - 0.12) / 0.6) };
        // a slow breathing glow: a little brighter and back every 6 s
        let breath = if self.still { 0.0 } else { 0.5 - 0.5 * (TAU * t / 6.0).cos() };
        let bright = (1.0 + 0.18 * breath) * (1.0 + 0.8 * flash);
        let lit = |c: Rgb| c.map(|v| (v * bright).min(255.0));

        let f = self.fit.as_ref().unwrap();
        let low = self.colours[1];
        let glow_col = col(lit(mix(low, self.pulse.map_or(low, |p| p.0), pulse)), if self.still { 1.0 } else { 0.55 + 0.45 * pulse });
        let (mut glow, mut chars) = (Vec::<Sprite>::new(), Vec::<Sprite>::new());
        for (r, row) in cells.iter().enumerate() {
            for (c, &(ch, dim)) in row.iter().enumerate() {
                if ch == ' ' || !f.big.has(ch) {
                    continue;
                }
                // one line of text has no rows to fade over: the middle of its fade
                let colour = if rows == 1 && !self.solid { mix(self.colours[0], self.colours[1], 0.5) } else { row_colour(&self.colours, r, rows, dim, self.solid) };
                let (x, y) = (f.x0 + c as f32 * f.cw, f.y0 + r as f32 * f.line);
                glow.push(f.big.at(x, y, ch, glow_col));
                chars.push(f.big.at(x, y, ch, col(lit(colour), 1.0)));
            }
        }
        // the date under it, and the waiting apps' dots under that
        let date = moment.date_text(self.twelve);
        let (step, date_col) = if self.still { (f.em * 0.6, col(low, 0.7)) } else { (f.em * 0.68, col(low.map(|v| v * 0.7), 1.0)) };
        let date_x = (f.big.dims.w - date.chars().count() as f32 * step) / 2.0;
        let date_chars: Vec<Sprite> = date.chars().enumerate().filter(|(_, c)| *c != ' ' && f.small.has(*c)).map(|(i, c)| f.small.at(date_x + i as f32 * step, f.date_y, c, date_col)).collect();
        let (dots, over) = if self.still { (Vec::new(), None) } else { self.dots.lay(apps, now, f.big.dims.w as f64 / 2.0, f.dots_y as f64, f.em as f64, look.cursor) };
        // a still draws the characters twice, as clock.js still() does: with
        // their shadow, then again over it (their soft edges come out heavier)
        let twice: &[Sprite] = if self.still { &chars } else { &[] };
        f.big.paint_to(out, Some([0.0; 3]), &[Layer::Glow(&glow), Layer::Chars(&chars), Layer::Chars(twice), Layer::Flat(&dots)]);
        f.small.paint_to(out, None, &[Layer::Chars(&date_chars)]);
        over
    }
}

/// The date as a line of small text over a picture already drawn (the styles
/// that draw their digits themselves), with whatever goes under it
pub struct DateLine {
    small: Sprites,
    pub em: f32,
}

impl DateLine {
    /// `gpu`: None draws on the CPU
    pub fn new(gpu: Device, to: Target, em: f32) -> DateLine {
        let (w, h) = (to.px_w as f32 / to.dpr, to.px_h as f32 / to.dpr);
        let dims = Dims { w, h, dpr: to.dpr, font_px: em, cw: em * 0.6, ch: em * 1.2, cols: (w / (em * 0.6)).ceil() as u32, rows: (h / (em * 1.2)).ceil() as u32, fill: false };
        DateLine { small: Sprites::new(gpu, to, dims, "abcdefghijklmnopqrstuvwxyz0123456789,:·", FONT_REGULAR, 200), em }
    }
    pub fn paint_to(&self, out: &mut Out, text: &str, top: f32, colour: [f32; 4], flat: &[Corner]) {
        // letters a little apart (0.08 em), the line centred
        let step = self.em * 0.68;
        let x0 = (self.small.dims.w - text.chars().count() as f32 * step) / 2.0;
        let y = top + (0.6 - 0.4127) * self.em;
        let chars: Vec<Sprite> = text.chars().enumerate().filter(|(_, c)| *c != ' ' && self.small.has(*c)).map(|(i, c)| self.small.at(x0 + i as f32 * step, y, c, colour)).collect();
        self.small.paint_to(out, None, &[Layer::Chars(&chars), Layer::Flat(flat)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::{pack, unpack};

    /// The CRT layer kept (on the CPU: drawn once into a picture of its own,
    /// then laid over each frame) looks like its triangles drawn straight in
    #[test]
    fn a_kept_layer_draws_like_its_triangles() {
        let (w, h) = (320, 180);
        let to = Target { format: wgpu::TextureFormat::Rgba8Unorm, px_w: w, px_h: h, dpr: 1.0 };
        let dims = Dims::new(w, h, 1.0, crate::gpu::FontSize { rows: 20.0, min: 8.0, max: 12.0, line: 1.0 });
        let sprites = Sprites::new(None, to, dims, "x", FONT_REGULAR, 100);
        let crt = crt_layer(w as f64, h as f64);
        let kept = sprites.keep_triangles(None, &crt);
        let grey = pack(120, 90, 60);
        let (mut direct, mut laid) = (Frame::new(w as usize, h as usize), Frame::new(w as usize, h as usize));
        direct.px.fill(grey);
        sprites.paint_to(&mut Out::Cpu(&mut direct), None, &[Layer::Flat(&crt)]);
        // twice: the second frame uses the picture kept from the first
        for _ in 0..2 {
            laid.px.fill(grey);
            sprites.paint_to(&mut Out::Cpu(&mut laid), None, &[Layer::KeptFlat(&kept, 0..crt.len() as u32)]);
        }
        let most = direct.px.iter().zip(&laid.px).map(|(p, q)| (0..3).map(|k| (unpack(*p)[k] as i32 - unpack(*q)[k] as i32).abs()).max().unwrap_or(0)).max().unwrap_or(0);
        assert!(direct.px.iter().any(|&p| p != grey), "the CRT layer drew nothing");
        assert!(most <= 1, "kept and direct differ by {most} levels");
    }
}
