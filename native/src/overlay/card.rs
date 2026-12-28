//! The now-playing card (the web version's nowplaying.js): what's playing in
//! a corner of each monitor: the album cover in coloured characters, a little
//! equaliser, the title, the artist and a progress bar. Shown on hover, always,
//! or for a few seconds when the song changes.
//!
//!   - The cover is the real cover shrunk to a grid of cells: brightness picks
//!     a character, each cell keeps the cover's colour. A song without a cover
//!     gets a pattern made from its title.
//!   - A new song decodes in left to right; paused, the cover cools to a dim
//!     grey-green ghost of itself; on play it decodes back.
//!   - Rest the cursor on the cover and a ring of characters fills round it in
//!     1.5 s, then it pauses or plays.
//!
//!   - With the sound tool on, one more line says where it plays. Rest on it
//!     and the outputs open beside it; rest on one and it plays there, its
//!     name decoding in on the line.
//!
//! `Music` is the song and its cover, shared by every monitor; `Card` is one
//! monitor's card.

use super::draw::{Canvas, Line, Rgb, Run, Style, WHITE};
use super::quads::{Item, Tex};
use super::{Haze, MusicCfg, Placed, Shared, Tools, View, ease, epoch_ms, layout};
use serde_json::Value;

const RAMP: [char; 9] = ['.', ':', '-', '=', '+', '*', '#', '%', '@'];
const SCRAMBLE: [char; 14] = ['!', '#', '%', '@', '*', 'x', '&', '?', '/', '\\', '<', '>', '=', '+'];
const DECODE: f64 = 0.9;
const COOL: f64 = 3.0;
const COOL_RGB: Rgb = [80.0, 130.0, 105.0];
const ZONE_W: f32 = 220.0; // the corner you rest in, CSS px
const ZONE_H: f32 = 140.0;
const EDGE_X: f32 = 40.0;
const EDGE_TOP: f32 = 34.0;
const EDGE_BOTTOM: f32 = 80.0; // clear of a taskbar
const SHOW_AFTER: f64 = 0.5;
const HIDE_AFTER: f64 = 1.0;
const SHOW_ON_CHANGE: f64 = 6.0;
const RING_WAIT: f64 = 0.25; // on the cover before the ring starts
const RING_FILL: f32 = 1.5;
const FRAMES: [&str; 5] = ["|.:|", ":|.|", ".||:", "|:.|", ".:|."];
const BAR: usize = 18;

/// The outputs: rest this long on their line to open the list, and this long
/// on one to play there; its name decodes in over `NAME_IN`
const OPEN_AFTER: f64 = 0.5;
const CHOOSE_AFTER: f64 = 0.8;
const NAME_IN: f64 = 0.7;
const OUT_LINE: f32 = 16.8;

/// Where it plays, and where it could (the sound tool's "sound" event)
struct Outputs {
    name: String,
    /// id, name, playing there
    list: Vec<(String, String, bool)>,
    /// when the name last changed
    since: f64,
}

impl Outputs {
    /// The name, still decoding in just after it changed
    fn said(&self, now: f64) -> String {
        let t = ((now - self.since) / NAME_IN) as f32;
        let n = self.name.chars().count().max(1) as f32;
        let tick = (now * 16.0) as usize;
        let pick = |(i, c): (usize, char)| if c == ' ' || t >= (i as f32 + 1.0) / n { c } else { SCRAMBLE[(i * 7 + tick * 5) % SCRAMBLE.len()] };
        self.name.chars().enumerate().map(pick).collect()
    }
}

/// The cover's size in characters: twice as many columns as rows is square on screen
fn size_of(name: &str) -> (usize, usize) {
    match name {
        "small" => (24, 12),
        "large" => (44, 22),
        _ => (32, 16),
    }
}

struct Track {
    player_name: String,
    title: String,
    artist: String,
    playing: bool,
    position_ms: f64,
    length_ms: f64,
    at: f64,
    cover: String,
    song: String,
}

/// One cell of the cover: how far up the ramp, and its colour
#[derive(Clone, Copy)]
struct Cell {
    i: usize,
    c: Rgb,
}

#[derive(Default)]
pub struct Music {
    track: Option<Track>,
    cols: usize,
    rows: usize,
    cells: Vec<Cell>,
    glow: Rgb,
    /// what each cell shows right now (decoding and cooling change it)
    shown: Vec<(char, Rgb)>,
    jitter: Vec<f32>,
    lag: Vec<f32>,
    decoding: Option<f64>,
    cool: f32,
    cooling: Option<(f64, f32)>,
    /// goes up whenever `shown` changes: the cards draw their covers again
    version: u64,
    /// "show when the song changes": up until then
    change_until: f64,
    seed: u32,
    outputs: Option<Outputs>,
}

impl Music {
    fn random(&mut self) -> f32 {
        // xorshift: any sequence will do
        let mut x = self.seed.max(1);
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.seed = x;
        (x % 10_000) as f32 / 10_000.0
    }

    /// The app's "nowplaying" event: the song, or null
    pub fn set_track(&mut self, v: &Value, prefs: &MusicCfg, now: f64) {
        let text = |key: &str| v[key].as_str().unwrap_or("").to_string();
        let num = |key: &str| v[key].as_f64().unwrap_or(0.0);
        let before = self.track.take();
        if text("title").is_empty() {
            self.version += 1;
            return;
        }
        let track = Track { player_name: text("player_name"), title: text("title"), artist: text("artist"), playing: v["playing"].as_bool().unwrap_or(false), position_ms: num("position_ms"), length_ms: num("length_ms"), at: num("at"), cover: text("cover"), song: text("song") };
        let new_song = before.as_ref().is_none_or(|b| b.song != track.song || b.cover != track.cover);
        let was_playing = before.as_ref().map(|b| b.playing);
        let playing = track.playing;
        self.track = Some(track);
        if new_song {
            self.load(&prefs.size, before.is_some() && playing, now);
            if before.is_some() && prefs.show == "change" {
                self.change_until = now + SHOW_ON_CHANGE;
            }
        } else if was_playing != Some(playing) {
            if playing {
                // decode back in from the cooled cover
                (self.cool, self.cooling, self.decoding) = (0.0, None, Some(now));
                self.new_lag();
            } else {
                (self.decoding, self.cooling) = (None, Some((now, self.cool)));
            }
        }
        self.version += 1;
    }

    /// The sound tool: where it plays ("on": false when the tool is off)
    pub fn set_outputs(&mut self, v: &Value, now: f64) {
        if !v["on"].as_bool().unwrap_or(false) {
            self.outputs = None;
            return;
        }
        let name = v["name"].as_str().unwrap_or("").to_string();
        let since = match &self.outputs {
            Some(o) if o.name == name => o.since,
            Some(_) => now,
            None => -10.0,
        };
        let text = |o: &Value, k: &str| o[k].as_str().unwrap_or("").to_string();
        let list = v["list"].as_array().map(|l| l.iter().map(|o| (text(o, "id"), text(o, "name"), o["on"].as_bool().unwrap_or(false))).collect()).unwrap_or_default();
        self.outputs = Some(Outputs { name, list, since });
    }

    /// The cover's size changed (Settings)
    pub fn resize(&mut self, size: &str, now: f64) {
        if self.track.is_some() {
            self.load(size, false, now);
        }
    }

    fn new_lag(&mut self) {
        self.lag = (0..self.rows).map(|_| self.random() * 0.25).collect();
    }

    /// The song's cover as cells, shown at once or decoded in
    fn load(&mut self, size: &str, animate: bool, now: f64) {
        let Some(track) = &self.track else { return };
        let (cols, rows) = size_of(size);
        let picture = decode(&track.cover).unwrap_or_else(|| pattern(&format!("{}\u{1}{}", track.title, track.artist)));
        let playing = track.playing;
        (self.cells, self.glow) = to_cells(&picture, cols, rows);
        let fresh = cols != self.cols || rows != self.rows || self.shown.len() != cols * rows;
        (self.cols, self.rows) = (cols, rows);
        if self.seed == 0 {
            self.seed = (epoch_ms() as u64 & 0xffff_ffff) as u32 | 1;
        }
        if fresh {
            self.jitter = (0..cols * rows).map(|_| self.random()).collect();
        }
        (self.cool, self.cooling) = (if playing { 0.0 } else { 1.0 }, None);
        if animate && !fresh {
            self.decoding = Some(now);
            self.new_lag();
        } else {
            self.decoding = None;
            self.settle();
        }
        self.version += 1;
    }

    /// Every cell as the cover has it, cooled as far as it is
    fn settle(&mut self) {
        self.shown = self.cells.iter().zip(&self.jitter).map(|(k, j)| cool_cell(*k, self.cool, *j)).collect();
    }

    /// Once a frame: a decode or a cooling moves on
    pub fn tick(&mut self, now: f64) {
        if let Some(t0) = self.decoding {
            let t = ((now - t0) / DECODE) as f32;
            let mut done = true;
            for y in 0..self.rows {
                for x in 0..self.cols {
                    let at = x as f32 / self.cols as f32 * 0.75 + self.lag.get(y).copied().unwrap_or(0.0); // when this cell starts
                    let i = y * self.cols + x;
                    let k = self.cells[i];
                    if t < at {
                        done = false; // the old cover is still there
                    } else if t < at + 0.12 {
                        done = false;
                        let pick = (self.random() * SCRAMBLE.len() as f32) as usize % SCRAMBLE.len();
                        self.shown[i] = (SCRAMBLE[pick], k.c);
                    } else {
                        self.shown[i] = (RAMP[k.i], k.c);
                    }
                }
            }
            if done {
                self.decoding = None;
            }
            self.version += 1;
        }
        if let Some((t0, from)) = self.cooling {
            self.cool = (from + ((now - t0) / COOL) as f32).min(1.0);
            self.settle();
            if self.cool >= 1.0 {
                self.cooling = None;
            }
            self.version += 1;
        }
    }
}

/// Cooling: a cell drains towards a dim phosphor grey-green and thins down the
/// ramp; a cooled cover stays readable as a ghost of itself
fn cool_cell(k: Cell, amount: f32, jitter: f32) -> (char, Rgb) {
    let t = (amount * 1.5 - jitter * 0.5).clamp(0.0, 1.0); // this cell's own progress
    if t <= 0.0 {
        return (RAMP[k.i], k.c);
    }
    let dim = 1.0 - 0.25 * t;
    let i = k.i.min(1).max((k.i as f32 * (1.0 - 0.6 * t)).round() as usize);
    (RAMP[i], [0, 1, 2].map(|n| ((k.c[n] + (COOL_RGB[n] - k.c[n]) * t) * dim).round()))
}

/// A picture as plain colours: `side` by `side`, 3 numbers (0..255) a pixel
struct Picture {
    side: usize,
    rgb: Vec<f32>,
}

/// The cover the app sent (a data: URL of a JPEG or PNG), cut to its middle square
fn decode(url: &str) -> Option<Picture> {
    use base64::Engine;
    let data = url.split_once("base64,")?.1;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).ok()?;
    let img = image::load_from_memory(&bytes).ok()?.to_rgb8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    let side = w.min(h);
    if side == 0 {
        return None;
    }
    // a wide picture (a video's) is cut to its middle
    let (x0, y0) = ((w - side) / 2, (h - side) / 2);
    let mut rgb = Vec::with_capacity(side * side * 3);
    for y in 0..side {
        for x in 0..side {
            rgb.extend(img.get_pixel((x0 + x) as u32, (y0 + y) as u32).0.map(|v| v as f32));
        }
    }
    Some(Picture { side, rgb })
}

fn hsl(h: f32, s: f32, l: f32) -> Rgb {
    let a = s * l.min(1.0 - l);
    let f = |n: f32| {
        let k = (n + h / 30.0) % 12.0;
        (l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0
    };
    [f(0.0), f(8.0), f(4.0)]
}

/// A cover for a song without one: two colours and a circle, from its title
fn pattern(seed: &str) -> Picture {
    let mut h: u32 = 2166136261;
    for unit in seed.encode_utf16() {
        h = (h ^ unit as u32).wrapping_mul(16777619);
    }
    let mut rnd = || {
        h = (h ^ (h >> 15)).wrapping_mul(2246822507);
        (h % 1000) as f32 / 1000.0
    };
    let hue = rnd() * 360.0;
    let (from, to) = (hsl(hue, 0.7, 0.18), hsl((hue + 40.0 + rnd() * 80.0) % 360.0, 0.75, 0.45));
    let dot = hsl((hue + 180.0) % 360.0, 0.8, 0.7);
    let (cx, cy, r) = (20.0 + rnd() * 56.0, 20.0 + rnd() * 56.0, 12.0 + rnd() * 18.0);
    let side = 96;
    let mut rgb = Vec::with_capacity(side * side * 3);
    for y in 0..side {
        for x in 0..side {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let inside = (px - cx).hypot(py - cy) <= r;
            let k = (px + py) / (2.0 * side as f32);
            rgb.extend(if inside { dot } else { [0, 1, 2].map(|n| from[n] + (to[n] - from[n]) * k) });
        }
    }
    Picture { side, rgb }
}

/// A picture shrunk to cols x rows cells, and the colour its glow takes (its brightest, most colourful cells count most)
fn to_cells(p: &Picture, cols: usize, rows: usize) -> (Vec<Cell>, Rgb) {
    let mut cells = Vec::with_capacity(cols * rows);
    let (mut sum, mut weight) = ([0.0f32; 3], 0.0f32);
    for cy in 0..rows {
        for cx in 0..cols {
            // every pixel under the cell, averaged
            let (x0, x1) = (cx * p.side / cols, ((cx + 1) * p.side / cols).max(cx * p.side / cols + 1).min(p.side));
            let (y0, y1) = (cy * p.side / rows, ((cy + 1) * p.side / rows).max(cy * p.side / rows + 1).min(p.side));
            let mut c = [0.0f32; 3];
            for y in y0..y1 {
                for x in x0..x1 {
                    for n in 0..3 {
                        c[n] += p.rgb[(y * p.side + x) * 3 + n];
                    }
                }
            }
            let count = ((x1 - x0) * (y1 - y0)).max(1) as f32;
            let mut c = c.map(|v| v / count);
            let lum = (0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]) / 255.0;
            let i = ((lum.sqrt() * (RAMP.len() - 1) as f32).round() as usize).min(RAMP.len() - 1);
            // very dark colours are lifted so they show on black
            let top = c[0].max(c[1]).max(c[2]);
            if top < 80.0 {
                c = c.map(|v| (v * 80.0 / top.max(1.0)).min(255.0));
            }
            let w = (top - c[0].min(c[1]).min(c[2]) + 20.0) * lum;
            for n in 0..3 {
                sum[n] += c[n] * w;
            }
            weight += w;
            cells.push(Cell { i, c: c.map(f32::floor) });
        }
    }
    let glow = if weight > 0.0 { sum.map(|v| v / weight) } else { [51.0, 255.0, 153.0] };
    let most = glow[0].max(glow[1]).max(glow[2]).max(1.0);
    (cells, glow.map(|v| (v / most * 255.0).round()))
}

fn mmss(ms: f64) -> String {
    let s = (ms / 1000.0).floor().max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The ring's cells in order, clockwise from the middle of the top
fn ring_path(w: usize, h: usize) -> Vec<(usize, usize)> {
    let mid = w / 2;
    let mut p = Vec::new();
    p.extend((mid..w).map(|x| (x, 0)));
    p.extend((1..h).map(|y| (w - 1, y)));
    p.extend((0..w - 1).rev().map(|x| (x, h - 1)));
    p.extend((0..h - 1).rev().map(|y| (0, y)));
    p.extend((1..mid).map(|x| (x, 0)));
    p
}

#[derive(Default)]
pub struct CardOut {
    pub changed: bool,
    /// the ring filled: pause or play
    pub toggle: bool,
    /// play on this output from now on
    pub choose: Option<String>,
}

#[derive(Default)]
pub struct Card {
    hovered: bool,
    in_since: Option<f64>,
    out_since: Option<f64>,
    a: f32,
    // rest to pause
    ring: f32,
    on_cover: bool,
    spent: bool,
    cover_since: f64,
    ring_a: f32,
    ring_gone_at: Option<f64>,
    ring_shown: bool,
    /// after a toggle: when to check that the player followed, and what it was doing
    check: Option<(f64, bool, String)>,
    said: Option<(String, f64)>,
    // pictures and where they go, px
    cover: Option<(Tex, f32)>,
    cover_version: u64,
    ring_pic: Option<(Tex, f32, usize)>,
    meta: Option<Placed>,
    meta_key: String,
    haze: Haze,
    cover_at: (f32, f32, f32, f32),
    meta_at: (f32, f32),
    card: (f32, f32, f32, f32),
    cell: (f32, f32),
    stale: bool,
    // the outputs: how long the cursor has been on their line, the open list
    line_since: Option<f64>,
    open: bool,
    open_a: f32,
    /// the output under the cursor and since when; one rest chooses once
    on_row: Option<(usize, f64)>,
    chose: bool,
    list: Option<Placed>,
    list_key: String,
    list_at: (f32, f32),
}

impl Card {
    /// The song or the settings changed: everything is drawn again
    pub fn stale(&mut self) {
        self.stale = true;
    }

    pub fn frame(&mut self, t: &mut Tools, s: &Shared, music: &Music, view: View, cursor: Option<(f32, f32)>, now: f64, dt: f32) -> CardOut {
        let mut out = CardOut::default();
        let cfg = &s.music;
        let Some(track) = music.track.as_ref().filter(|_| cfg.on && s.hover.on && !music.shown.is_empty()) else {
            out.changed = ease(&mut self.a, 0.0, dt, 0.6);
            if self.a == 0.0 && self.cover.is_some() {
                *self = Card::default();
            }
            return out;
        };
        let d = view.d;
        let (right, bottom) = (cfg.corner.ends_with("right"), cfg.corner.starts_with("bottom"));
        let shown = self.a > 0.0;

        // ---- hover: rest in the corner; once shown, the whole card (and a margin) keeps it up ----
        let inside = cursor.is_some_and(|(x, y)| {
            let (cx, cy, cw, ch) = self.card;
            layout::in_zone(view, &cfg.corner, (ZONE_W, ZONE_H), (x, y)) || (shown && x * d >= cx - 40.0 * d && x * d <= cx + cw + 40.0 * d && y * d >= cy - 40.0 * d && y * d <= cy + ch + 40.0 * d)
        });
        if cfg.show == "always" {
            (self.hovered, self.in_since, self.out_since) = (false, None, None);
        } else if inside {
            self.out_since = None;
            if !self.hovered && now - *self.in_since.get_or_insert(now) >= SHOW_AFTER {
                (self.hovered, self.in_since) = (true, None);
            }
        } else {
            self.in_since = None;
            if self.hovered && now - *self.out_since.get_or_insert(now) >= HIDE_AFTER {
                (self.hovered, self.out_since) = (false, None);
            }
        }
        let want = cfg.show == "always" || self.hovered || now < music.change_until;
        out.changed |= ease(&mut self.a, if want { 1.0 } else { 0.0 }, dt, 0.6);
        if self.a == 0.0 && !want {
            (self.ring, self.on_cover, self.spent, self.ring_shown) = (0.0, false, false, false);
            return out;
        }

        // ---- the text beside the cover ----
        let pos = (track.position_ms + if track.playing { (epoch_ms() - track.at).max(0.0) } else { 0.0 }).min(if track.length_ms > 0.0 { track.length_ms } else { f64::INFINITY });
        let glow = music.glow;
        let fade = if track.playing { 1.0 } else { 0.6 };
        let eq = if track.playing { FRAMES[(epoch_ms() / 500.0) as usize % FRAMES.len()] } else { "...." };
        let bar = if track.length_ms > 0.0 {
            let k = ((pos / track.length_ms) * BAR as f64).round().clamp(0.0, BAR as f64) as usize;
            vec![Run::new(format!("{} ", mmss(pos)), glow, 0.55), Run::new("=".repeat(k), glow, 1.0).glow(glow, 0.7), Run::new(format!("{} {}", "-".repeat(BAR - k), mmss(track.length_ms)), glow, 0.55)]
        } else {
            vec![Run::new(track.player_name.clone(), glow, 0.55)]
        };
        if self.said.as_ref().is_some_and(|said| now >= said.1) {
            self.said = None;
        }
        let said = self.said.as_ref().map(|s| s.0.clone()).unwrap_or_default();
        let output = music.outputs.as_ref().map(|o| o.said(now)).unwrap_or_default();
        let key = format!("{output}{bottom}{eq}{}{}{}{}{glow:?}{right}{d}{said}", track.title, track.artist, bar.iter().map(|r| r.s.as_str()).collect::<String>(), track.playing);
        if key != self.meta_key || self.meta.is_none() {
            self.meta_key = key;
            let wide = 360.0 * d;
            let title = t.ty.fitted(&track.title, 17.0 * d, true, wide);
            let by = t.ty.fitted(if track.artist.is_empty() { &track.player_name } else { &track.artist }, 13.0 * d, false, wide);
            let gap = 4.0 * d;
            let mut lines = vec![
                Line { px: 13.0 * d, h: 13.0 * d, gap, bold: false, runs: vec![Run::new(eq, glow, fade).glow(glow, 0.6 * fade)] },
                Line { px: 17.0 * d, h: 22.1 * d, gap, bold: true, runs: vec![Run::new(title, WHITE, fade).glow(glow, 0.7 * fade)] },
                Line { px: 13.0 * d, h: 16.9 * d, gap, bold: false, runs: vec![Run::new(by, glow, 0.85)] },
                Line { px: 12.0 * d, h: 16.8 * d, gap, bold: false, runs: bar },
            ];
            if !said.is_empty() {
                lines.push(Line { px: 12.0 * d, h: 16.8 * d, gap: 0.0, bold: false, runs: vec![Run::new(said, glow, 0.85)] });
            }
            if !output.is_empty() {
                // on the side the list opens to, so nothing moves when it does
                let runs = vec![Run::new("on ", glow, 0.55), Run::new(output, glow, 0.9).glow(glow, 0.4)];
                let line = Line { px: 12.0 * d, h: OUT_LINE * d, gap: if bottom { gap } else { 0.0 }, bold: false, runs };
                if bottom {
                    lines.insert(0, line);
                } else {
                    lines.push(line);
                }
            }
            let written = t.ty.write(&lines, 3.0 * d, right);
            self.meta = Some(Placed::new(t, written));
            out.changed = true;
        }
        let (meta_w, meta_h) = self.meta.as_ref().map_or((0.0, 0.0), |m| (m.w, m.h));

        // ---- where everything goes: the cover at the corner's side, the text beside it, lined up at the screen's edge ----
        let (cw, ch) = (t.ty.cell(12.0 * d, false), (12.0 * d).round());
        let (cover_w, cover_h) = (music.cols as f32 * cw, music.rows as f32 * ch);
        let (card_w, card_h) = (cover_w + 18.0 * d + meta_w, cover_h.max(meta_h));
        let (card_x, card_y) = layout::place(view, &cfg.corner, card_w, card_h, (EDGE_X, EDGE_TOP, EDGE_BOTTOM));
        let cover_x = if right { card_x + card_w - cover_w } else { card_x };
        let meta_x = if right { card_x } else { card_x + cover_w + 18.0 * d };
        let (cover_y, meta_y) = if bottom { (card_y + card_h - cover_h, card_y + card_h - meta_h) } else { (card_y, card_y) };
        self.card = (card_x, card_y, card_w, card_h);
        self.cover_at = (cover_x.round(), cover_y.round(), cover_w, cover_h);
        self.meta_at = (meta_x, meta_y);
        self.cell = (cw, ch);
        self.haze.fit(t, card_w.round(), card_h.round(), 30.0 * d, 26.0 * d, 40.0 * d, 18.0 * d, 0.55);

        // ---- the cover, drawn again when a cell changed ----
        if self.cover.is_none() || self.cover_version != music.version || self.stale {
            self.cover_version = music.version;
            let sigma = 2.0 * d;
            let pad = (sigma * 3.0).ceil() + 2.0;
            let mut canvas = Canvas::new((cover_w + pad * 2.0).ceil() as usize, (cover_h + pad * 2.0).ceil() as usize);
            let mut one = [0u8; 4];
            let lit = 0.35 * (1.0 - music.cool);
            for (i, (chr, colour)) in music.shown.iter().enumerate() {
                let mut st = Style::new(12.0 * d, *colour);
                if lit > 0.0 {
                    st.glow = Some((glow, lit));
                }
                t.ty.text(&mut canvas, chr.encode_utf8(&mut one), pad + (i % music.cols) as f32 * cw, pad + (i / music.cols) as f32 * ch, ch, &st);
            }
            self.cover = Some((t.quads.tex(t.gpu, &canvas.finish(sigma)), pad));
            out.changed = true;
        }
        self.stale = false;

        // ---- rest on the cover: the ring fills, then pause or play ----
        let resting = cfg.rest_to_pause && shown && cursor.is_some_and(|(x, y)| {
            let (px, py, pad) = (x * d, y * d, 6.0 * d);
            px >= cover_x - pad && px <= cover_x + cover_w + pad && py >= cover_y - pad && py <= cover_y + cover_h + pad
        });
        if resting != self.on_cover {
            self.on_cover = resting;
            if resting {
                self.cover_since = now;
            } else {
                self.spent = false; // it may fire again once the cursor has left the cover
            }
        }
        if self.on_cover && !self.spent {
            if now - self.cover_since > RING_WAIT {
                self.ring = (self.ring + dt / RING_FILL).min(1.0);
                (self.ring_shown, self.ring_gone_at) = (true, None);
            }
        } else if !self.spent {
            self.ring = (self.ring - dt * 3.0 / RING_FILL).max(0.0); // rewinds three times as fast
        }
        if self.ring >= 1.0 && !self.spent {
            self.spent = true;
            out.toggle = true;
            // the player answers through the next look; if it hasn't changed in a
            // few seconds, the card says so instead of nothing happening
            self.check = Some((now + 4.0, track.playing, track.song.clone()));
            self.ring_gone_at = Some(now + 0.35);
        }
        if !self.spent && self.ring == 0.0 {
            self.ring_shown = false;
        }
        if self.ring_gone_at.is_some_and(|at| now >= at) {
            (self.ring_gone_at, self.ring_shown, self.ring) = (None, false, 0.0);
        }
        if let Some((at, was, song)) = &self.check {
            if now >= *at {
                if track.song == *song && track.playing == *was {
                    let who = if track.player_name.is_empty() { "the player" } else { &track.player_name };
                    self.said = Some((format!("{who} didn't {}", if *was { "pause" } else { "play" }), now + 3.0));
                }
                self.check = None;
            }
        }
        out.changed |= ease(&mut self.ring_a, if self.ring_shown { 1.0 } else { 0.0 }, dt, 0.5);
        if self.ring_a > 0.0 {
            let (w, h) = (music.cols + 2, music.rows + 2);
            let path = ring_path(w, h);
            let full = self.spent || self.ring >= 1.0;
            let n = if full { path.len() } else { (self.ring * path.len() as f32).round() as usize };
            if self.ring_pic.as_ref().is_none_or(|r| r.2 != n) {
                let sigma = 3.0 * d;
                let pad = (sigma * 3.0).ceil() + 2.0;
                let mut canvas = Canvas::new((w as f32 * cw + pad * 2.0).ceil() as usize, (h as f32 * ch + pad * 2.0).ceil() as usize);
                for (i, &(x, y)) in path.iter().enumerate() {
                    let corner = (x == 0 || x == w - 1) && (y == 0 || y == h - 1);
                    let (chr, st) = if i < n {
                        // the leading end burns brightest
                        let head = i + 3 >= n && !full;
                        (if corner { "+" } else if y == 0 || y == h - 1 { "-" } else { "|" }, Style::new(12.0 * d, if head { WHITE } else { glow }).glow(glow, 0.8))
                    } else {
                        (".", Style::new(12.0 * d, glow).alpha(0.22))
                    };
                    t.ty.text(&mut canvas, chr, pad + x as f32 * cw, pad + y as f32 * ch, ch, &st);
                }
                self.ring_pic = Some((t.quads.tex(t.gpu, &canvas.finish(sigma)), pad, n));
                out.changed = true;
            }
        }
        self.outputs(t, music, view, cursor, right, bottom, now, dt, &mut out);
        out
    }

    /// Where the outputs' line is, and the open list, px (for the tests)
    #[cfg(test)]
    pub fn outputs_at(&self) -> ((f32, f32), Option<(f32, f32)>) {
        let (y, h) = (self.meta_at.1, self.meta.as_ref().map_or(0.0, |m| m.h));
        let on_top = self.meta_at.1 > 350.0;
        ((self.meta_at.0, if on_top { y } else { y + h - OUT_LINE }), self.list.as_ref().map(|_| self.list_at))
    }

    /// The outputs' line and the list it opens
    #[allow(clippy::too_many_arguments)]
    fn outputs(&mut self, t: &mut Tools, music: &Music, view: View, cursor: Option<(f32, f32)>, right: bool, bottom: bool, now: f64, dt: f32, out: &mut CardOut) {
        let d = view.d;
        let Some(o) = music.outputs.as_ref() else {
            (self.open, self.open_a, self.list) = (false, 0.0, None);
            return;
        };
        let (meta_w, meta_h) = self.meta.as_ref().map_or((0.0, 0.0), |m| (m.w, m.h));
        let row = OUT_LINE * d;
        // the line's box and the list's: x, y, width, height in px
        let line = (self.meta_at.0, if bottom { self.meta_at.1 } else { self.meta_at.1 + meta_h - row }, meta_w, row);
        let list = self.list.as_ref().map_or((0.0, 0.0, 0.0, 0.0), |l| (self.list_at.0, self.list_at.1, l.w, l.h));
        let at = cursor.map(|(x, y)| (x * d, y * d));
        let within = |b: (f32, f32, f32, f32), pad: f32| at.is_some_and(|(x, y)| x >= b.0 - pad && x < b.0 + b.2 + pad && y >= b.1 - pad && y < b.1 + b.3 + pad);

        if within(line, 2.0 * d) && self.a > 0.5 {
            let since = *self.line_since.get_or_insert(now);
            self.open |= now - since >= OPEN_AFTER;
        } else {
            self.line_since = None;
            self.open &= within(list, 14.0 * d);
        }
        // resting on one of them
        let mut picked = None;
        if self.open && self.open_a > 0.5 && within(list, 0.0) {
            let k = ((at.unwrap_or_default().1 - list.1) / row) as usize;
            if k < o.list.len() {
                picked = Some(k);
                match self.on_row {
                    Some((was, since)) if was == k => {
                        if now - since >= CHOOSE_AFTER && !self.chose && !o.list[k].2 {
                            (self.chose, out.choose) = (true, Some(o.list[k].0.clone()));
                        }
                    }
                    _ => (self.on_row, self.chose) = (Some((k, now)), false),
                }
            }
        }
        if picked.is_none() {
            (self.on_row, self.chose) = (None, false);
        }
        out.changed |= ease(&mut self.open_a, if self.open { 1.0 } else { 0.0 }, dt, 0.25);
        if self.open_a == 0.0 {
            self.list = None;
            self.list_key.clear();
            return;
        }
        let glow = music.glow;
        let key = format!("{picked:?}{right}{d}{:?}{glow:?}", o.list);
        if key == self.list_key {
            return;
        }
        self.list_key = key;
        let wide = o.list.iter().map(|o| o.1.chars().count()).max().unwrap_or(0);
        let lines: Vec<Line> = o
            .list
            .iter()
            .enumerate()
            .map(|(i, (_, name, on))| {
                let here = picked == Some(i);
                let dot = Run::new(if *on { "● " } else { "○ " }, glow, if here { 1.0 } else { 0.6 });
                let name = format!("{name:<wide$}");
                let name = if here { Run::new(name, WHITE, 1.0).glow(glow, 0.7) } else { Run::new(name, glow, 0.7) };
                Line { px: 12.0 * d, h: row, gap: 0.0, bold: false, runs: vec![dot, name] }
            })
            .collect();
        let written = t.ty.write(&lines, 3.0 * d, right);
        let (w, h) = (written.w, written.h);
        self.list = Some(Placed::new(t, written));
        let x = if right { line.0 + line.2 - w } else { line.0 };
        self.list_at = (x, if bottom { line.1 - h - 4.0 * d } else { line.1 + row + 4.0 * d });
        out.changed = true;
    }

    pub fn items<'a>(&'a self, items: &mut Vec<Item<'a>>) {
        if self.a <= 0.0 {
            return;
        }
        let (Some((cover, pad)), Some(meta)) = (&self.cover, &self.meta) else { return };
        // a faint dark patch behind it, no edge, so the wallpaper doesn't mix into the cover
        items.extend(self.haze.item(self.card.0, self.card.1, self.card.2.round(), self.card.3.round(), self.a));
        items.push(Item::at(cover, self.cover_at.0 - pad, self.cover_at.1 - pad, self.a));
        if let (Some((ring, pad, _)), true) = (&self.ring_pic, self.ring_a > 0.0) {
            items.push(Item::at(ring, self.cover_at.0 - self.cell.0 - pad, self.cover_at.1 - self.cell.1 - pad, self.a * self.ring_a));
        }
        items.push(meta.item(self.meta_at.0, self.meta_at.1, self.a));
        if let (Some(list), true) = (&self.list, self.open_a > 0.0) {
            items.push(list.item(self.list_at.0, self.list_at.1, self.a * self.open_a));
        }
    }
}
