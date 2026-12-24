//! The writing itself: what someone typed becomes lines of letters, the letters
//! become pen strokes in the order a hand makes them, and the strokes become
//! ink in the character cells, each with the moment the pen reached it.

use super::ascii::{self, Ascii, SHADOW};
use super::letters::{BLACK, COMPOSED, HAND, Letter, MARKS, Stroke};
use crate::gpu::FONT_BOLD;
use crate::noise::{Seeded, smooth, vn};
use std::f32::consts::{PI, TAU};
use std::sync::LazyLock;

/// JetBrains Mono Bold in its parts: the Latin the app already draws with, and
/// the letters only this wallpaper needs
static MONO: LazyLock<Vec<fontdue::Font>> = LazyLock::new(|| {
    let parts: [&[u8]; 5] = [
        FONT_BOLD,
        include_bytes!("../../../assets/JetBrainsMono-Bold-LatinExt.ttf"),
        include_bytes!("../../../assets/JetBrainsMono-Bold-Greek.ttf"),
        include_bytes!("../../../assets/JetBrainsMono-Bold-Cyrillic.ttf"),
        include_bytes!("../../../assets/JetBrainsMono-Bold-Vietnamese.ttf"),
    ];
    parts.iter().map(|b| fontdue::Font::from_bytes(*b, fontdue::FontSettings::default()).expect("the bundled font")).collect()
});

/// The fonts (Settings → words → font): five hands that draw their letters out
/// of fine characters, and five whose letters are characters (ascii.rs)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Font {
    Blackletter,
    Italic,
    Brush,
    Line,
    Mono,
    Slant,
    Big,
    Larry,
    Colossal,
    Shadow,
}

/// All of them
#[cfg(test)]
pub const ALL: [Font; 10] = [Font::Blackletter, Font::Italic, Font::Brush, Font::Line, Font::Mono, Font::Slant, Font::Big, Font::Larry, Font::Colossal, Font::Shadow];

impl Font {
    pub fn named(name: &str) -> Font {
        match name {
            "black" => Font::Blackletter,
            "italic" => Font::Italic,
            "brush" => Font::Brush,
            "line" => Font::Line,
            "mono" => Font::Mono,
            "big" => Font::Big,
            "larry" => Font::Larry,
            "colossal" => Font::Colossal,
            "shadow" => Font::Shadow,
            // the default, the font of AfterGlow's own logo
            _ => Font::Slant,
        }
    }
    /// The letters built out of characters, for a font that has them
    pub fn ascii(self) -> Option<&'static Ascii> {
        Some(match self {
            Font::Slant => ascii::figlet("slant"),
            Font::Big => ascii::figlet("big"),
            Font::Larry => ascii::figlet("larry"),
            Font::Colossal => ascii::figlet("colossal"),
            Font::Shadow => &SHADOW,
            _ => return None,
        })
    }
    /// How far the letters lean, and how much bigger a line's first letter is
    fn slant(self) -> f32 {
        match self {
            Font::Italic => 0.17,
            Font::Brush => 0.05,
            _ => 0.0,
        }
    }
    fn first(self) -> f32 {
        match self {
            Font::Blackletter => 1.18,
            Font::Italic => 1.12,
            Font::Brush => 1.15,
            _ => 1.0,
        }
    }
    /// Can this hand write `c`?
    pub fn writes(self, c: char) -> bool {
        if let Some(font) = self.ascii() {
            return font.writes(c);
        }
        if self == Font::Mono { !c.is_whitespace() && mono_font(c).is_some() } else { drawn(self, c).is_some() }
    }
}

fn mono_font(c: char) -> Option<&'static fontdue::Font> {
    MONO.iter().find(|f| f.lookup_glyph_index(c) != 0)
}

/// How far a word space is, and one line under the next
const SPACE: f32 = 4.8;
const STEP: f32 = 22.0;
/// JetBrains Mono at this size has small letters about as tall as the drawn ones
const MONO_EM: f32 = 18.2;

/// The strokes of `c` in a drawn hand: how far the next letter is, the strokes,
/// and whether they are straight pieces (blackletter's own) or curves
fn drawn(font: Font, c: char) -> Option<(f32, Vec<Vec<[f32; 2]>>, bool)> {
    let find = |set: &'static [Letter], c: char| set.iter().find(|l| l.c == c);
    let (base, mark) = match COMPOSED.iter().find(|m| m.0 == c) {
        Some(&(_, base, mark)) => (base, Some(&MARKS[mark as usize])),
        None => (c, None),
    };
    let own = if font == Font::Blackletter { find(BLACK, base) } else { None };
    let letter = own.or_else(|| find(HAND, base))?;
    let copy = |s: &Stroke| s.to_vec();
    let mut strokes: Vec<Vec<[f32; 2]>> = letter.strokes.iter().map(copy).collect();
    if let Some(mark) = mark {
        if matches!(base, 'i' | 'j') && !mark.under {
            strokes.pop(); // its dot gives way to the accent
        }
        let top = if base.is_uppercase() || "bdfhkl".contains(base) { -14.5 } else { -10.0 };
        let (x, y) = ((letter.adv - 1.8) / 2.0, if mark.under { 0.0 } else { top });
        strokes.extend(mark.strokes.iter().map(|s| s.iter().map(|p| [p[0] + x, p[1] + y]).collect()));
    }
    Some((letter.adv, strokes, own.is_some()))
}

/// The lines for a screen: a tall one has room for more, shorter ones
pub fn lines(text: &str, font: Font, tall: bool) -> Vec<Vec<char>> {
    if tall { lines_of(text, font, 6, 10) } else { lines_of(text, font, 3, 18) }
}

/// What was typed as the lines that are written: words wrapped, letters this
/// hand can't write left out, at most `most` lines of `long` letters.
/// (Whole characters all the way: never cut a string by its bytes, which would
/// panic inside a letter like é and put the text in a problem report.)
pub fn lines_of(text: &str, font: Font, most: usize, long: usize) -> Vec<Vec<char>> {
    let mut out: Vec<Vec<char>> = Vec::new();
    let plain = |c: char| match c {
        '‘' | '’' => '\'',
        '“' | '”' => '"',
        '–' | '—' => '-',
        c => c,
    };
    for raw in text.split('\n') {
        let mut line: Vec<char> = Vec::new();
        for word in raw.split_whitespace() {
            let mut w: Vec<char> = Vec::new();
            for c in word.chars().map(plain) {
                match c {
                    '…' => w.extend(['.'; 3]),
                    'ß' if !font.writes(c) => w.extend(['s'; 2]), // the usual spelling without one
                    c if font.writes(c) => w.push(c),
                    _ => {}
                }
            }
            if w.is_empty() {
                continue;
            }
            if !line.is_empty() && line.len() + 1 + w.len() > long {
                out.push(std::mem::take(&mut line));
            } else if !line.is_empty() {
                line.push(' ');
            }
            line.extend(w);
        }
        if !line.is_empty() {
            out.push(line);
        }
    }
    out.truncate(most);
    for line in &mut out {
        line.truncate(long);
    }
    out
}

enum Pen {
    /// a broad edge held at 42 degrees
    Nib,
    /// a round brush that runs dry
    Brush,
    /// an even line, brightest down its middle
    Tube,
}

struct Drawn {
    pen: Pen,
    /// straight pieces between the points, not a curve through them
    straight: bool,
    /// x, y and width, in letter units
    pts: Vec<[f32; 3]>,
}

enum Piece {
    Stroke(Drawn),
    /// a letter of JetBrains Mono standing at x, y
    Type(char, f32, f32),
}

struct Part {
    piece: Piece,
    /// which letter it belongs to, and how long the hand takes, seconds
    letter: u8,
    dur: f32,
}

/// One cell with ink in it
pub struct Ink {
    pub i: u32,
    pub ink: f32,
    /// when the pen reached it, seconds into the writing, and as a share of it
    pub at: f32,
    pub o: f32,
    pub letter: u8,
    pub dice: f32,
    /// the character it always is, as its slot from 1 (letters made of
    /// characters); 0: a character by how bright it is
    pub slot: u8,
}

/// The text written on one screen
pub struct Writing {
    pub cells: Vec<Ink>,
    /// how long it takes, seconds
    pub dur: f32,
    /// the letters waiting apps take, in order: first letters of lines, of
    /// words, then the rest
    pub lamps: Vec<u8>,
    /// the middle of the text and half its size, CSS px
    pub mid: [f32; 2],
    pub half: [f32; 2],
}

/// The character grid: its size and a cell's, CSS px
#[derive(Clone, Copy)]
pub struct Grid {
    pub cols: usize,
    pub rows: usize,
    pub cw: f32,
    pub ch: f32,
    pub w: f32,
    pub h: f32,
}

/// Ink is laid down on a finer grid than the characters: 3 by 5 to a cell
const SX: usize = 3;
const SY: usize = 5;

struct Paper {
    w: usize,
    h: usize,
    dx: f32,
    dy: f32,
    tone: Vec<f32>,
    when: Vec<f32>,
    letter: Vec<u8>,
}

impl Paper {
    fn put(&mut self, x: f32, y: f32, tone: f32, when: f32, letter: u8) {
        let (i, j) = ((x / self.dx).floor(), (y / self.dy).floor());
        if i < 0.0 || j < 0.0 || i as usize >= self.w || j as usize >= self.h {
            return;
        }
        let n = j as usize * self.w + i as usize;
        if tone > self.tone[n] {
            self.tone[n] = tone;
            self.letter[n] = letter;
        }
        self.when[n] = self.when[n].min(when);
    }
}

fn mix(a: f32, b: f32, f: f32) -> f32 {
    a + (b - a) * f
}

/// How good a lamp a letter is: 0 a line's first, 1 a word's first, 2 any
/// other, 3 a sign (a dash or a comma is a poor lamp)
fn rank(c: char, line_start: &mut bool, word_start: &mut bool) -> u8 {
    if !c.is_alphanumeric() {
        return 3;
    }
    let rank = if *line_start { 0 } else if *word_start { 1 } else { 2 };
    (*line_start, *word_start) = (false, false);
    rank
}
/// The letters as lamps, best first
fn in_order(ranks: &[u8]) -> Vec<u8> {
    let mut lamps: Vec<u8> = (0..ranks.len() as u8).collect();
    lamps.sort_by_key(|&l| ranks[l as usize]); // (keeps the order inside a rank)
    lamps
}

/// Letters made of characters, laid out for a screen: they need a grid as
/// coarse as the letters are big, so this comes before the grid
pub struct Laid {
    marks: Vec<ascii::Mark>,
    cols: usize,
    rows: usize,
    lamps: Vec<u8>,
    /// the characters it uses, for the atlas
    pub glyphs: String,
    /// the font size, CSS px, and a line's height for it
    pub px: f32,
    pub line: f32,
}

/// `text` in a font whose letters are characters, for a screen `w` by `h` CSS px
pub fn lay(text: &str, font: Font, w: f32, h: f32) -> Option<Laid> {
    let ascii = font.ascii()?;
    let lines = lines(text, font, h > w);
    let (marks, cols, rows) = ascii.lay(&lines);
    if marks.is_empty() {
        return None;
    }
    let mut ranks = Vec::new();
    for line in &lines {
        let (mut line_start, mut word_start) = (true, true);
        for &c in line {
            if c == ' ' {
                word_start = true;
            } else {
                ranks.push(rank(c, &mut line_start, &mut word_start));
            }
        }
    }
    let mut glyphs: Vec<char> = marks.iter().map(|m| m.c).collect();
    glyphs.sort_unstable();
    glyphs.dedup();
    let line = if font == Font::Shadow { 1.25 } else { 1.12 };
    // as big as fits, but never huge (a letter alone would fill the screen)
    let mut px = (w * 0.84 / (cols as f32 * 0.6)).min(h * 0.8 / (rows as f32 * line)).min(h.min(w) / 16.0);
    // (a cell is whole px, and on a small picture rounding up could push the last letters off it)
    while px > 2.0 && ((px * 0.6).round() * cols as f32 > w * 0.95 || (px * line).round() * rows as f32 > h * 0.95) {
        px -= 0.25;
    }
    Some(Laid { marks, cols, rows, lamps: in_order(&ranks), glyphs: glyphs.into_iter().collect(), px, line })
}

/// Where the words stand across the screen (the `place` option)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spot {
    /// a little right of the middle on a wide screen, where there are usually icons on the left
    Clear,
    Centre,
    Left,
}

impl Spot {
    pub fn named(name: &str) -> Spot {
        match name {
            "center" => Spot::Centre,
            "left" => Spot::Left,
            _ => Spot::Clear,
        }
    }
    /// The middle of words `2 * half` px wide; `clear` is where Clear puts it,
    /// a share of the width. Keeps a margin, or centres what is too wide for one.
    fn middle(self, g: Grid, half: f32, clear: f32) -> f32 {
        let edge = g.w * 0.06;
        let (left, right) = ((half + edge).min(g.w / 2.0), (g.w - half - edge).max(g.w / 2.0));
        match self {
            Spot::Left => left,
            Spot::Clear if g.w >= g.h => (g.w * clear).clamp(left, right),
            _ => g.w / 2.0,
        }
    }
}

/// The laid out letters on the grid made for them
pub fn place(laid: &Laid, spot: Spot, g: Grid) -> Writing {
    let (w, h) = (laid.cols as f32 * g.cw, laid.rows as f32 * g.ch);
    let left = (spot.middle(g, w / 2.0, 0.55) - w / 2.0).max(0.0);
    let (c0, r0) = ((left / g.cw).round() as usize, ((g.h - h).max(0.0) / 2.0 / g.ch).round() as usize);
    let n = laid.lamps.len();
    // where each letter starts and ends, for the pen to cross it
    let mut span = vec![(usize::MAX, 0usize); n];
    for m in &laid.marks {
        let s = &mut span[m.letter];
        *s = (s.0.min(m.col), s.1.max(m.col + 1));
    }
    // half a second a letter, a long text quicker
    let each = 0.5f32.min(14.0 / n as f32);
    let dur = each * n as f32;
    let mut cells: Vec<Ink> = laid
        .marks
        .iter()
        .filter(|m| c0 + m.col < g.cols && r0 + m.row < g.rows)
        .map(|m| {
            let (from, to) = span[m.letter];
            let across = (m.col - from) as f32 / (to - from) as f32;
            // (the lower rows a touch later, like a stroke coming down)
            let at = each * (m.letter as f32 + 0.8 * across + 0.04 * (m.row % 5) as f32);
            let slot = laid.glyphs.chars().position(|c| c == m.c).map_or(0, |k| k as u8 + 1);
            let i = ((r0 + m.row) * g.cols + c0 + m.col) as u32;
            Ink { i, ink: 1.0, at, o: at / dur, letter: m.letter as u8, dice: crate::noise::hash3(m.col as i32, m.row as i32, 0), slot }
        })
        .collect();
    cells.sort_by_key(|c| c.i);
    Writing { cells, dur, lamps: laid.lamps.clone(), mid: [c0 as f32 * g.cw + w / 2.0, r0 as f32 * g.ch + h / 2.0], half: [w / 2.0, h / 2.0] }
}

/// The text as parts to draw, in letter units, with its box [left, top, right,
/// bottom] and the letters waiting apps take
fn lay_out(text: &[Vec<char>], font: Font, rnd: &mut Seeded) -> (Vec<Part>, [f32; 4], Vec<u8>) {
    let mut parts: Vec<Part> = Vec::new();
    // each letter's rank as a lamp: 0 a line's first, 1 a word's, 2 the rest, 3 signs
    let mut ranks: Vec<u8> = Vec::new();
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    let mut see = |x: f32, y: f32, r: f32| b = [b[0].min(x - r), b[1].min(y - r), b[2].max(x + r), b[3].max(y + r)];
    for (row, line) in text.iter().enumerate() {
        let (mut x, y0) = (0.0f32, row as f32 * STEP);
        let (mut line_start, mut word_start) = (true, true);
        for (i, &c) in line.iter().enumerate() {
            if c == ' ' {
                x += if font == Font::Mono { 0.6 * MONO_EM } else { SPACE };
                word_start = true;
                continue;
            }
            let letter = ranks.len() as u8;
            ranks.push(rank(c, &mut line_start, &mut word_start));
            if font == Font::Mono {
                parts.push(Part { piece: Piece::Type(c, x, y0), letter, dur: 0.45 });
                see(x + 1.0, y0 - 13.3, 0.0);
                see(x + 10.0, y0 + if "gjpqy".contains(c) { 4.0 } else { 0.0 }, 0.0);
                x += 0.6 * MONO_EM;
                continue;
            }
            let Some((adv, strokes, straight)) = drawn(font, c) else { continue };
            let k = if i == 0 { font.first() } else { 1.0 };
            // a brush's letters don't stand quite straight
            let (hop, turn) = if font == Font::Brush { ((rnd.next() as f32 - 0.5) * 1.8, (rnd.next() as f32 - 0.5) * 0.12) } else { (0.0, 0.0) };
            for s in &strokes {
                let len: f32 = s.windows(2).map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1])).sum();
                let n = s.len();
                let pts: Vec<[f32; 3]> = s
                    .iter()
                    .enumerate()
                    .map(|(q, p)| {
                        let (mut px, mut py) = (x + (p[0] - p[1] * font.slant()) * k, y0 + p[1] * k);
                        let w = k * match font {
                            Font::Italic => 2.35,
                            Font::Line => 1.75,
                            Font::Brush if len < 2.0 => 2.8,
                            // full where it lands, thinning to where it lifts
                            Font::Brush => {
                                let s = q as f32 / (n - 1) as f32;
                                3.2 - 2.0 * s * s + if n > 2 && q == 1 { 0.3 } else { 0.0 }
                            }
                            _ => 2.5,
                        };
                        px -= (py - y0) * turn;
                        py += hop;
                        see(px, py, w / 2.0);
                        [px, py, w]
                    })
                    .collect();
                let pen = match font {
                    Font::Blackletter | Font::Italic => Pen::Nib,
                    Font::Line => Pen::Tube,
                    _ => Pen::Brush,
                };
                parts.push(Part { piece: Piece::Stroke(Drawn { pen, straight, pts }), letter, dur: 0.1 + len * 0.011 });
            }
            let room = match font {
                Font::Line => 0.5,
                Font::Brush => 1.3,
                _ => 0.0,
            };
            x += (adv + room) * k;
        }
    }
    // a long text is written faster: never much more than a quarter of a minute
    let total: f32 = parts.iter().map(|p| p.dur).sum();
    let quick = (14.0 / total.max(0.1)).min(1.0);
    for p in &mut parts {
        p.dur *= quick;
    }
    (parts, b, in_order(&ranks))
}

/// A point along a stroke: place, width, direction, length so far (CSS px)
#[derive(Clone, Copy)]
struct Step {
    x: f32,
    y: f32,
    w: f32,
    a: f32,
    d: f32,
}

/// A stroke's points -> close steps along it; at a corner the pen turns on the spot
fn trace(pts: &[[f32; 3]], straight: bool) -> Vec<Step> {
    let mut raw: Vec<[f32; 3]> = Vec::new();
    for i in 0..pts.len() - 1 {
        let (a, b, c, d) = (pts[i.saturating_sub(1)], pts[i], pts[i + 1], pts[(i + 2).min(pts.len() - 1)]);
        let n = (((c[0] - b[0]).hypot(c[1] - b[1]) / 0.9).ceil() as usize).max(1);
        for q in 0..n {
            let t = q as f32 / n as f32;
            // a Catmull-Rom curve through the points
            let curve = |k: usize| 0.5 * (2.0 * b[k] + (c[k] - a[k]) * t + (2.0 * a[k] - 5.0 * b[k] + 4.0 * c[k] - d[k]) * t * t + (3.0 * b[k] - a[k] - 3.0 * c[k] + d[k]) * t * t * t);
            raw.push(if straight { [mix(b[0], c[0], t), mix(b[1], c[1], t), mix(b[2], c[2], t)] } else { [curve(0), curve(1), mix(b[2], c[2], smooth(0.0, 1.0, t))] });
        }
    }
    raw.push(pts[pts.len() - 1]);
    let mut out: Vec<Step> = Vec::with_capacity(raw.len());
    for i in 0..raw.len() {
        let (p, next, before) = (raw[i], raw[(i + 1).min(raw.len() - 1)], raw[i.saturating_sub(1)]);
        let mut a = (next[1] - before[1]).atan2(next[0] - before[0]);
        let mut d = 0.0;
        if let Some(&last) = out.last() {
            a -= ((a - last.a) / TAU).round() * TAU; // the short way round
            d = last.d + (p[0] - last.x).hypot(p[1] - last.y);
            let turns = ((a - last.a).abs() / 0.06).min(PI / 0.06) as usize;
            for k in 1..turns {
                out.push(Step { x: p[0], y: p[1], w: p[2], a: mix(last.a, a, k as f32 / turns as f32), d });
            }
        }
        out.push(Step { x: p[0], y: p[1], w: p[2], a, d });
    }
    out
}

/// One stroke of the pen onto the paper, starting at second `t0`
fn stroke(paper: &mut Paper, s: &Drawn, letter: u8, t0: f32, dur: f32) {
    let steps = trace(&s.pts, s.straight);
    let len = steps.last().map_or(1.0, |p| p.d).max(0.001);
    let mean = (steps.iter().map(|p| p.w).sum::<f32>() / steps.len() as f32).max(0.001);
    let fine = paper.dx.min(paper.dy);
    let grain = (t0 * 31.7) % 50.0; // each stroke its own bristles
    // where the ink starts to run out, where it is gone, how much
    let (dry0, dry1, dry) = if matches!(s.pen, Pen::Brush) { (0.45, 1.05, 0.75) } else { (0.4, 1.0, 0.25) };
    let nib = matches!(s.pen, Pen::Nib);
    for p in &steps {
        let along = p.d / len;
        let half = p.w / 2.0;
        let n = ((p.w / fine * if nib { 4.0 } else { 1.6 }).ceil() as usize).max(2);
        let k = smooth(dry0, dry1, along) * dry;
        // a hand slows into the ends of a stroke
        let when = t0 + dur * (along + 0.09 * (TAU * along).sin());
        let (sin, cos) = p.a.sin_cos();
        for q in 0..=n {
            let u = q as f32 / n as f32 * 2.0 - 1.0;
            let (x, y) = if nib {
                // the edge at 42 degrees, with a little thickness of its own
                let up = ((q % 3) as f32 - 1.0) * half * 0.3;
                (p.x + u * half * 0.743 + up * 0.669, p.y - u * half * 0.669 + up * 0.743)
            } else {
                let skew = if matches!(s.pen, Pen::Brush) { 0.35 * u * half } else { 0.0 };
                (p.x - sin * u * half + cos * skew, p.y + cos * u * half + sin * skew)
            };
            if matches!(s.pen, Pen::Tube) {
                paper.put(x, y, 1.05 - 0.6 * u * u, when, letter);
                continue;
            }
            // the bristles: lanes that run along the stroke
            let v = p.d / mean;
            let lane = 0.55 * vn(u * 3.6 + 20.0 + grain, v * 0.3, 0) + 0.45 * vn(u * 9.0 + 70.0 + grain, v * 0.22 + 9.0, 0);
            let body = smooth(k * 0.62 - 0.14, k * 0.62 + 0.1, lane);
            if body >= 0.03 {
                paper.put(x, y, body * (0.3 + 0.95 * smooth(0.22, 0.75, lane)) * (1.0 - 0.3 * u.abs().powi(5)) * (1.0 - 0.25 * k), when, letter);
            }
        }
    }
    if nib {
        return;
    }
    // round ends
    for (p, start) in [(steps[0], true), (steps[steps.len() - 1], false)] {
        let r = p.w / 2.0;
        let (nx, ny) = ((r / paper.dx * 2.0).ceil() as i32, (r / paper.dy * 2.0).ceil() as i32);
        for j in -ny..=ny {
            for i in -nx..=nx {
                let (x, y) = (i as f32 * paper.dx / 2.0, j as f32 * paper.dy / 2.0);
                let q = x.hypot(y) / r;
                if q < 1.0 {
                    let tone = if matches!(s.pen, Pen::Tube) { 1.05 - 0.6 * q * q } else if start { 0.6 } else { 0.25 };
                    paper.put(p.x + x, p.y + y, tone, t0 + if start { 0.0 } else { dur }, letter);
                }
            }
        }
    }
}

/// A letter of JetBrains Mono standing at (x, y), `em` px: laid down left to right, lit along its edges
fn print(paper: &mut Paper, c: char, (x0, y0): (f32, f32), em: f32, letter: u8, t0: f32, dur: f32) {
    let Some(font) = mono_font(c) else { return };
    // drawn with square pixels as fine as the paper's finer side
    let px = paper.dx.min(paper.dy) * 0.8;
    let (m, cover) = font.rasterize(c, em / px);
    let (w, h) = (m.width as i32, m.height as i32);
    let at = |i: i32, j: i32| if i < 0 || j < 0 || i >= w || j >= h { 0.0 } else { cover[(j * w + i) as usize] as f32 / 255.0 };
    let ring: Vec<(i32, i32)> = (0..8).map(|k| (k as f32 * PI / 4.0).sin_cos()).map(|(s, c)| ((c * em * 0.05 / px).round() as i32, (s * em * 0.05 / px).round() as i32)).collect();
    let unit = em / MONO_EM;
    for j in 0..h {
        for i in 0..w {
            let v = at(i, j);
            if v < 0.35 {
                continue;
            }
            let edge = 1.0 - ring.iter().map(|&(a, b)| at(i + a, j + b)).sum::<f32>() / 8.0;
            let (x, y) = (x0 + (m.xmin + i) as f32 * px, y0 - (m.ymin + h - 1 - j) as f32 * px);
            let tone = v * (0.62 + 0.55 * edge + 0.35 * vn(x / unit * 0.5, y / unit * 0.9, 0));
            paper.put(x, y, tone, t0 + dur * i as f32 / w as f32, letter);
        }
    }
}

/// `text` written on a screen of `g`'s size
pub fn write(text: &str, font: Font, spot: Spot, g: Grid, seed: i32) -> Writing {
    let tall = g.h > g.w;
    let lines = lines(text, font, tall);
    let mut rnd = Seeded::new(seed * 977 + 13);
    let (parts, b, lamps) = lay_out(&lines, font, &mut rnd);
    let empty = Writing { cells: Vec::new(), dur: 0.0, lamps: Vec::new(), mid: [g.w / 2.0, g.h / 2.0], half: [0.0, 0.0] };
    if parts.is_empty() {
        return empty;
    }
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    // one letter unit in px: no taller than 0.8 of the screen, no wider than it has room for
    let unit = (g.h * (0.8 / h).min(0.0145)).min(g.w * if tall { 0.88 } else { 0.8 } / w);
    let half = [w * unit / 2.0, h * unit / 2.0];
    let mid = [spot.middle(g, half[0], 0.56), g.h / 2.0];
    let place = |x: f32, y: f32| (mid[0] + (x - (b[0] + b[2]) / 2.0) * unit, mid[1] + (y - (b[1] + b[3]) / 2.0) * unit);

    let n = g.cols * SX * g.rows * SY;
    let mut paper = Paper { w: g.cols * SX, h: g.rows * SY, dx: g.cw / SX as f32, dy: g.ch / SY as f32, tone: vec![0.0; n], when: vec![f32::MAX; n], letter: vec![0; n] };
    let mut t0 = 0.0;
    for part in &parts {
        match &part.piece {
            Piece::Stroke(s) => {
                let pts = s.pts.iter().map(|p| { let (x, y) = place(p[0], p[1]); [x, y, p[2] * unit] }).collect();
                let on_screen = Drawn { pen: match s.pen { Pen::Nib => Pen::Nib, Pen::Brush => Pen::Brush, Pen::Tube => Pen::Tube }, straight: s.straight, pts };
                stroke(&mut paper, &on_screen, part.letter, t0, part.dur);
                t0 += 0.04; // the pen moves to the next one
            }
            Piece::Type(c, x, y) => print(&mut paper, *c, place(*x, *y), MONO_EM * unit, part.letter, t0, part.dur),
        }
        t0 += part.dur;
    }

    let mut cells = Vec::new();
    for r in 0..g.rows {
        for c in 0..g.cols {
            let (mut sum, mut at, mut best, mut letter) = (0.0, f32::MAX, 0.0, 0);
            for y in 0..SY {
                for x in 0..SX {
                    let k = (r * SY + y) * paper.w + c * SX + x;
                    let tone = paper.tone[k];
                    if tone > 0.0 {
                        sum += tone;
                        at = at.min(paper.when[k]);
                        if tone > best {
                            (best, letter) = (tone, paper.letter[k]);
                        }
                    }
                }
            }
            if sum > 0.25 {
                cells.push(Ink { i: (r * g.cols + c) as u32, ink: sum / (SX * SY) as f32, at, o: (at / t0).min(1.0), letter, dice: crate::noise::hash3(c as i32, r as i32, 0), slot: 0 });
            }
        }
    }
    Writing { cells, dur: t0, lamps, mid, half }
}

/// The text option as the settings keep it, back to what was typed. Letters and
/// digits stand for themselves; anything else is its number in hexadecimal
/// between dashes ("the light" is `the-20-light`), so it is safe in a query.
pub fn decode(kept: &str) -> String {
    let mut out = String::new();
    // every second piece is a number
    for (k, piece) in kept.split('-').enumerate() {
        if k % 2 == 0 {
            out.push_str(piece);
        } else if let Some(c) = u32::from_str_radix(piece, 16).ok().and_then(char::from_u32) {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A constant's text in src/wallpapers/words.js (what Settings says a hand can write)
    fn in_settings(name: &str) -> String {
        let js = include_str!("../../../../src/wallpapers/words.js");
        let line = js.lines().find(|l| l.starts_with(&format!("export const {name} = "))).expect("the constant");
        let text = &line[line.find('`').unwrap() + 1..line.rfind('`').unwrap()];
        // a backslash there only says the next character is itself
        let mut out = String::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            out.push(if c == '\\' { chars.next().expect("something after the backslash") } else { c });
        }
        out
    }

    #[test]
    fn settings_knows_what_the_drawn_hands_write() {
        let mut ours: Vec<char> = HAND.iter().map(|l| l.c).chain(COMPOSED.iter().map(|c| c.0)).collect();
        ours.sort();
        assert_eq!(ours.iter().collect::<String>(), in_settings("DRAWN"));
        assert!(BLACK.iter().all(|b| HAND.iter().any(|h| h.c == b.c)));
        for font in [Font::Blackletter, Font::Italic, Font::Brush, Font::Line] {
            assert!(ours.iter().all(|&c| font.writes(c)), "{font:?}");
            assert!(!font.writes('ж') && !font.writes('日'));
        }
    }

    #[test]
    fn settings_knows_what_jetbrains_mono_writes() {
        // as pairs: from, to, from, to ...
        let mut runs: Vec<(char, char)> = Vec::new();
        for c in ('!'..='\u{24ff}').filter(|&c| !c.is_whitespace() && !c.is_control() && c != '\u{ad}' && !('\u{2000}'..='\u{206f}').contains(&c) && !('\u{300}'..='\u{36f}').contains(&c) && Font::Mono.writes(c)) {
            match runs.last_mut() {
                Some(r) if r.1 as u32 + 1 == c as u32 => r.1 = c,
                _ => runs.push((c, c)),
            }
        }
        let ours: String = runs.iter().flat_map(|r| [r.0, r.1]).collect();
        assert_eq!(ours, in_settings("MONO"));
        // everything on a keyboard, in every hand
        for font in [Font::Blackletter, Font::Italic, Font::Brush, Font::Line, Font::Mono] {
            assert!(('!'..='~').all(|c| font.writes(c)), "{font:?}");
        }
        assert!(Font::Mono.writes('ж') && Font::Mono.writes('λ') && Font::Mono.writes('ß') && !Font::Mono.writes('日'));
    }

    #[test]
    fn settings_knows_what_the_ascii_fonts_write() {
        // one line a font: its name, then what it has beyond the keyboard
        let js = include_str!("../../../../src/wallpapers/words.js");
        for (name, font) in [("slant", Font::Slant), ("big", Font::Big), ("larry", Font::Larry), ("colossal", Font::Colossal), ("shadow", Font::Shadow)] {
            assert!(('!'..='~').all(|c| font.writes(c)), "{name}");
            let extra: String = font.ascii().unwrap().all().into_iter().filter(|c| !c.is_ascii()).collect();
            assert!(js.contains(&format!("  {name}: \"{extra}\",\n")), "words.js EXTRA should have:\n  {name}: \"{extra}\",");
        }
    }

    #[test]
    fn letters_made_of_characters_fit_every_screen() {
        for font in ALL.into_iter().filter(|f| f.ascii().is_some()) {
            for (w, h) in [(1920u32, 1080u32), (1080, 1920), (480, 270), (270, 480), (3440, 900), (3840, 2160)] {
                for text in ["the light\nthat\nstays", "x", "one very long line of words that has to wrap somewhere on its way", "WWWWWWWWWWWWWWWWWWWW"] {
                    let laid = lay(text, font, w as f32, h as f32).unwrap();
                    let d = crate::gpu::Dims::new(w, h, 1.0, crate::gpu::FontSize { rows: 120.0, min: laid.px, max: laid.px, line: laid.line });
                    let t = place(&laid, Spot::Left, Grid { cols: d.cols as usize, rows: d.rows as usize, cw: d.cw, ch: d.ch, w: d.w, h: d.h });
                    assert_eq!(t.cells.len(), laid.marks.len(), "{font:?} {text:?} {w}x{h}: cut off");
                    assert!(t.cells.iter().all(|c| ((c.i as usize % d.cols as usize) + 1) as f32 * d.cw <= d.w && ((c.i as usize / d.cols as usize) + 1) as f32 * d.ch <= d.h), "{font:?} {text:?} {w}x{h}: over the edge");
                    assert!(t.dur > 0.0 && t.dur < 14.1 && t.cells.iter().all(|c| c.at <= t.dur));
                }
            }
        }
    }

    #[test]
    fn typed_text_wraps_and_is_never_too_long() {
        let say = |t: &str, f: Font, most, long| lines_of(t, f, most, long).iter().map(|l| l.iter().collect::<String>()).collect::<Vec<_>>();
        assert_eq!(say("the light\nthat\n\n stays ", Font::Blackletter, 3, 18), ["the light", "that", "stays"]);
        assert_eq!(say("one small thing at a time", Font::Line, 3, 18), ["one small thing at", "a time"]);
        assert_eq!(say("Größe “ja” ж", Font::Italic, 3, 18), ["Grösse \"ja\""]);
        assert_eq!(say("Größe", Font::Mono, 3, 18), ["Größe"]);
        assert_eq!(say("aaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nb\nc\nd", Font::Mono, 3, 18), ["aaaaaaaaaaaaaaaaaa", "b", "c"]);
        assert!(say(" \n 日本 ", Font::Brush, 3, 18).is_empty());
    }

    #[test]
    fn the_kept_text_comes_back_as_typed() {
        assert_eq!(decode("the-20-light-a-that-a-stays"), "the light\nthat\nstays");
        assert_eq!(decode("-e9--2d--1f600-x"), "é-😀x");
        // nonsense is left out, never an error
        assert_eq!(decode("a-zz-b-110000-"), "ab");
        assert_eq!(decode("-"), "");
    }

    #[test]
    fn every_hand_writes_on_every_screen() {
        for font in [Font::Blackletter, Font::Italic, Font::Brush, Font::Line, Font::Mono] {
            for (w, h, cw, ch) in [(1920.0, 1080.0, 5.0, 10.0), (1080.0, 1920.0, 5.0, 10.0), (480.0, 270.0, 3.0, 6.0), (3440.0, 900.0, 5.0, 9.0)] {
                let g = Grid { cols: (w / cw) as usize, rows: (h / ch) as usize, cw, ch, w, h };
                for text in ["the light\nthat\nstays", "x", "éÅç, Ůž! 0-9?", "one very long line of words that has to wrap somewhere on its way"] {
                    let t = write(text, font, Spot::Left, g, 7);
                    assert!(!t.cells.is_empty() && t.dur > 0.0 && t.dur < 22.0, "{font:?} {text:?} {}", t.dur);
                    assert!(t.cells.iter().all(|c| c.at.is_finite() && c.at <= t.dur + 0.1 && (c.letter as usize) < t.lamps.len()));
                    // inside the screen, with nothing cut off
                    let cols: Vec<usize> = t.cells.iter().map(|c| c.i as usize % g.cols).collect();
                    let rows: Vec<usize> = t.cells.iter().map(|c| c.i as usize / g.cols).collect();
                    assert!(*cols.iter().min().unwrap() > 0 && *cols.iter().max().unwrap() < g.cols - 1, "{font:?} {text:?} {w}x{h}");
                    assert!(*rows.iter().min().unwrap() > 0 && *rows.iter().max().unwrap() < g.rows - 1, "{font:?} {text:?} {w}x{h}");
                }
            }
        }
    }
}
