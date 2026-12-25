//! A focus round on the wallpaper (src-tauri/src/tools/focus.rs, the "focus"
//! event): a companion made for it in a corner of the main monitor, or the
//! time left where the clock would be. (The desk pet shows it too: pet.rs.
//! On the edge: edgejobs.rs.)
//!
//! The companions are small scenes of characters, 50 by 20, and all three say
//! how far the round is without a number:
//!   decode   noise settles into a word, left to right; it loosens on the break
//!   ember    glows, cools as time passes, and is ash on the break
//!   sunset   the sun sinks; the break is its afterglow
//! Rest the cursor on one and the time shows above it. Settings draws the same
//! (src/companions.js): keep the two in step.

use super::draw::{Canvas, Line, Rgb, Run, Style, WHITE, Written};
use super::quads::Item;
use super::{Placed, Shared, Tools, View, ease, epoch_ms, layout};
use serde_json::Value;

pub const GREEN: Rgb = [51.0, 255.0, 153.0];
pub const BLUE: Rgb = [125.0, 200.0, 255.0];

/// The round as the app told it
#[derive(Clone, Default)]
pub struct Focus {
    pub on: bool,
    /// a break, not a round of work
    pub rest: bool,
    /// when it ends (ms since 1970); None: paused, with `left` ms to go
    ends: Option<f64>,
    left: f64,
    total: f64,
    held: u64,
    /// edge, companion, pet or corner
    pub shows: String,
    companion: String,
    /// headphones, watching, asleep or none
    pub pet: String,
    /// the main monitor's number among the walls
    main: usize,
    /// when this phase began here (ms since 1970), for "break time"; 0: it didn't change
    turned: f64,
}

impl Focus {
    pub fn told(&mut self, v: &Value) {
        let was = (self.on, self.rest);
        let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let num = |k: &str| v[k].as_f64().unwrap_or(0.0);
        *self = Focus {
            on: v["on"].as_bool().unwrap_or(false),
            rest: v["phase"] == "break",
            ends: v["ends"].as_f64(),
            left: num("left"),
            total: num("total"),
            held: v["held"].as_u64().unwrap_or(0),
            shows: text("shows"),
            companion: text("companion"),
            pet: text("pet"),
            main: num("main") as usize,
            turned: self.turned,
        };
        if self.on && was.0 && was.1 != self.rest {
            self.turned = epoch_ms();
        }
    }

    fn left(&self) -> f64 {
        self.ends.map_or(self.left, |e| (e - epoch_ms()).max(0.0))
    }
    /// How far it is, 0..1
    fn part(&self) -> f32 {
        (1.0 - self.left() / self.total.max(1.0)).clamp(0.0, 1.0) as f32
    }
    /// "24:57", "1:05:00". On a paused monitor (`slow`) only every tenth
    /// second: it is drawn again whenever this changes, seen or not
    fn time(&self, slow: bool) -> String {
        let mut s = (self.left() / 1000.0).ceil() as u64;
        if slow && self.ends.is_some() {
            s = s.div_ceil(10) * 10;
        }
        if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{:02}:{:02}", s / 60, s % 60) }
    }
    fn name(&self) -> &'static str {
        if self.rest { "break" } else { "focus" }
    }
    pub fn colour(&self) -> Rgb {
        if self.rest { BLUE } else { GREEN }
    }
    /// What follows the time: "paused", "3 held", or nothing
    fn after(&self) -> String {
        if self.ends.is_none() {
            " · paused".into()
        } else if self.held > 0 {
            format!(" · {} held", self.held)
        } else {
            String::new()
        }
    }
    /// The first moments of a break or of the next round
    pub fn turning(&self) -> bool {
        self.on && epoch_ms() - self.turned < 3000.0
    }
    /// The desk pet's bubble
    pub fn said(&self, slow: bool) -> String {
        match (self.turning(), self.rest) {
            (true, true) => "break time".into(),
            (true, false) => "back to it".into(),
            _ => format!("{} {}{}", self.name(), self.time(slow), self.after()),
        }
    }
    /// The time stands in the corner where the clock would be
    pub fn in_corner(&self) -> bool {
        self.on && self.shows == "corner"
    }
}

const COLS: usize = 50;
const ROWS: usize = 20;
/// A companion's font size and line, CSS px
const PX: f32 = 11.0;
const LINE: f32 = 13.0;
const EDGE: (f32, f32, f32) = (30.0, 30.0, 64.0);
/// How often one is drawn again, seconds
const EVERY: f64 = 0.12;

/// One monitor's part of it
#[derive(Default)]
pub struct Shown {
    a: f32,
    pic: Option<Placed>,
    at: (f32, f32),
    size: (f32, f32),
    haze: super::Haze,
    /// the time above a companion, while the cursor is on it
    tip: Option<Placed>,
    tip_text: String,
    tip_a: f32,
    key: String,
    drawn: f64,
}

impl Shown {
    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, t: &mut Tools, s: &Shared, i: usize, view: View, cursor: Option<(f32, f32)>, paused: bool, now: f64, dt: f32) -> bool {
        let f = &s.focus;
        let companion = f.on && f.shows == "companion" && i == f.main;
        let corner = f.in_corner();
        let want = companion || corner;
        let mut changed = ease(&mut self.a, if want { 1.0 } else { 0.0 }, dt, 0.8);
        if !want {
            if self.a == 0.0 && self.pic.is_some() {
                *self = Shown::default();
            }
            return changed;
        }
        let d = view.d;
        if corner {
            let place = if s.clock.on { s.clock.corner.as_str() } else { "top-right" };
            let key = format!("corner{}{}{}{d}{place}", f.time(paused), f.name(), f.after());
            if key == self.key {
                return changed;
            }
            self.key = key;
            self.tip = None;
            let c = f.colour();
            let lines = [
                Line { px: 38.0 * d, h: 42.0 * d, gap: 4.0 * d, bold: false, runs: vec![Run::new(f.time(paused), c, 0.95).glow(c, 0.6)] },
                Line { px: 13.0 * d, h: 16.0 * d, gap: 0.0, bold: false, runs: vec![Run::new(format!("{}{}", f.name(), f.after()), c, 0.6)] },
            ];
            let written = t.ty.write(&lines, 4.0 * d, layout::sides(place).0);
            self.put(t, view, place, written);
            self.haze.fit(t, self.size.0, self.size.1, 14.0 * d, 10.0 * d, 30.0 * d, 16.0 * d, 0.45);
            return true;
        }

        // ---- a companion ----
        let on_it = cursor.is_some_and(|(x, y)| {
            let (x, y) = (x * d, y * d);
            x >= self.at.0 && x < self.at.0 + self.size.0 && y >= self.at.1 && y < self.at.1 + self.size.1
        });
        changed |= ease(&mut self.tip_a, if on_it { 1.0 } else { 0.0 }, dt, 0.25);
        let key = format!("{}{d}{}", f.companion, f.rest);
        // (standing still, it still follows the time: twice a minute)
        let every = if paused || crate::motion::reduced() { 30.0 } else { EVERY };
        if self.pic.is_none() || key != self.key || now - self.drawn >= every {
            (self.key, self.drawn, changed) = (key, now, true);
            // the first corner nothing else is in
            let place = ["bottom-right", "bottom-left", "top-right", "top-left"].into_iter().find(|c| !s.taken(c)).unwrap_or("bottom-right");
            let written = scene(t, &f.companion, f.rest, f.part(), now, d);
            self.put(t, view, place, written);
            self.haze.fit(t, self.size.0, self.size.1, 20.0 * d, 14.0 * d, 50.0 * d, 22.0 * d, 0.6);
        }
        if self.tip_a > 0.0 {
            let text = format!("{} · {}{}", f.name(), f.time(false), f.after());
            if self.tip.is_none() || text != self.tip_text {
                let line = [Line { px: 13.0 * d, h: 18.0 * d, gap: 0.0, bold: false, runs: vec![Run::new(text.clone(), WHITE, 0.9)] }];
                let written = t.ty.write(&line, 2.0 * d, false);
                self.tip = Some(Placed::new(t, written));
                (self.tip_text, changed) = (text, true);
            }
        }
        changed
    }

    fn put(&mut self, t: &Tools, view: View, place: &str, written: Written) {
        self.size = (written.w, written.h);
        self.at = layout::place(view, place, written.w, written.h, EDGE);
        self.pic = Some(Placed::new(t, written));
    }

    pub fn items<'a>(&'a self, items: &mut Vec<Item<'a>>, shift: (f32, f32)) {
        let (Some(pic), true) = (&self.pic, self.a > 0.0) else { return };
        let (x, y) = (self.at.0 + shift.0, self.at.1 + shift.1);
        items.extend(self.haze.item(x, y, self.size.0, self.size.1, self.a));
        items.push(pic.item(x, y, self.a));
        if let (Some(tip), true) = (&self.tip, self.tip_a > 0.0) {
            items.push(tip.item(x, y - tip.h, self.a * self.tip_a));
        }
    }
}

// ---- the three scenes ----

/// The mock's own noise (Settings draws with the same numbers)
fn hash(a: f32, b: f32) -> f32 {
    let s = (a as f64 * 127.1 + b as f64 * 311.7).sin() * 43758.5453;
    (s - s.floor()) as f32
}
fn vnoise(x: f32, y: f32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let ease = |f: f32| f * f * (3.0 - 2.0 * f);
    let (u, v) = (ease(x - xi), ease(y - yi));
    let (a, b, c, d) = (hash(xi, yi), hash(xi + 1.0, yi), hash(xi, yi + 1.0), hash(xi + 1.0, yi + 1.0));
    a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v
}
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 0..1 from dark green over the brand's to white
fn heat(h: f32) -> Rgb {
    const P: [Rgb; 5] = [[10.0, 40.0, 26.0], [30.0, 150.0, 95.0], GREEN, [190.0, 255.0, 222.0], WHITE];
    let x = h.clamp(0.0, 1.0) * 4.0;
    let i = (x as usize).min(3);
    super::draw::mix(P[i], P[i + 1], x - i as f32)
}

const RAMP: &[u8] = b" .:-=+*#%@";

/// The grid being drawn
struct Pen<'a, 'b> {
    t: &'a mut Tools<'b>,
    cv: Canvas,
    pad: f32,
    cw: f32,
    d: f32,
    now: f32,
}

impl Pen<'_, '_> {
    fn glyph(&mut self, c: f32, r: f32, ch: char, colour: Rgb, a: f32, glow: bool) {
        let mut st = Style::new(PX * self.d, colour).alpha(a.min(1.0));
        if glow {
            st = st.glow(colour, 0.8);
        }
        let line = LINE * self.d;
        self.t.ty.text(&mut self.cv, ch.encode_utf8(&mut [0; 4]), self.pad + c * self.cw, self.pad + r * line, line, &st);
    }
    /// One cell this bright (0..1 and over), its colour by `h`. Faint light
    /// breaks into specks.
    fn put(&mut self, c: usize, r: usize, b: f32, h: f32, ch: Option<char>) {
        let (mut b, mut ch) = (b, ch);
        if b < 0.035 {
            return;
        }
        if b < 0.13 {
            if hash(c as f32 * 3.1 + (self.now * 1.5).floor(), r as f32 * 1.7) > b * 6.0 {
                return;
            }
            b = 0.16;
            ch = ch.or(Some('.'));
        }
        let ch = ch.unwrap_or(RAMP[((b.min(1.0) * 10.0) as usize).clamp(1, 9)] as char);
        self.glyph(c as f32, r as f32, ch, heat(h), 0.22 + b * 0.85, b > 0.65);
    }
}

fn scene(t: &mut Tools, which: &str, rest: bool, part: f32, now: f64, d: f32) -> Written {
    let cw = t.ty.cell(PX * d, false);
    let sigma = 3.0 * d;
    let pad = (sigma * 3.0).ceil() + 2.0;
    let (w, h) = ((COLS as f32 * cw).ceil(), (ROWS as f32 * LINE * d).ceil());
    // (after hours f32 seconds are too coarse: the moving parts start again every 1000 s)
    let now = (now % 1000.0) as f32;
    let mut pen = Pen { t, cv: Canvas::new((w + pad * 2.0) as usize, (h + pad * 2.0) as usize), pad, cw, d, now };
    match which {
        "ember" => ember(&mut pen, rest, part),
        "sunset" => sunset(&mut pen, rest, part),
        _ => decode(&mut pen, rest, part),
    }
    Written { bitmap: pen.cv.finish(sigma), pad, w, h }
}

const WORD: [[&str; 5]; 5] = [
    ["####.", "#...#", "####.", "#...#", "####."],
    ["####.", "#...#", "####.", "#..#.", "#...#"],
    ["#####", "#....", "####.", "#....", "#####"],
    [".###.", "#...#", "#####", "#...#", "#...#"],
    ["#...#", "#..#.", "###..", "#..#.", "#...#"],
];
const NOISE: &[u8] = b"!#$%&*+=?<>/\\|~^0123456789abcdef";

fn decode(p: &mut Pen, rest: bool, part: f32) {
    // the word BREAK with a margin of 2
    let wide = WORD.len() * 6 - 1;
    let (bw, bh) = (wide + 4, 9);
    let (c0, r0) = ((COLS - bw) / 2, (ROWS - bh) / 2);
    let lit = |c: usize, r: usize| {
        let inside = (2..7).contains(&r) && c >= 2 && c - 2 < wide && (c - 2) % 6 < 5;
        inside && WORD[(c - 2) / 6][r - 2].as_bytes()[(c - 2) % 6] == b'#'
    };
    for r in 0..bh {
        for c in 0..bw {
            let (cf, rf) = (c as f32, r as f32);
            if !rest {
                // a soft front moving left to right: behind it the noise has settled
                let front = part * (bw as f32 + 3.0) - 1.5;
                if cf + hash(cf, rf) * 1.2 < front {
                    if lit(c, r) {
                        p.put(c0 + c, r0 + r, 0.95, 0.72, Some('#'));
                    } else if hash(cf * 7.0, rf * 3.0) > 0.9 {
                        p.put(c0 + c, r0 + r, 0.1, 0.4, Some('.'));
                    }
                    continue;
                }
                let tick = (p.now * 5.0 + hash(cf, rf) * 9.0).floor();
                let ch = NOISE[(hash(cf + tick * 0.37, rf + tick * 0.11) * NOISE.len() as f32) as usize % NOISE.len()] as char;
                let b = (0.28 + 0.3 * hash(cf * 5.0 + tick, rf)) * smooth(0.0, 0.02, part) * (1.0 - 0.35 * smooth(front - 4.0, front, cf));
                p.put(c0 + c, r0 + r, b, 0.45, Some(ch));
            } else if lit(c, r) {
                // the word loosens: each cell drifts off as a speck and fades
                let s = hash(cf * 13.0, rf * 7.0);
                let drift = smooth(s * 0.35, s * 0.35 + 0.5, part);
                let b = 0.95 * (1.0 - smooth(0.15 + s * 0.4, 0.75 + s * 0.25, part));
                if b < 0.04 {
                    continue;
                }
                let ch = if drift < 0.15 { '#' } else if drift < 0.5 { '*' } else if drift < 0.8 { '+' } else { '.' };
                let (dx, dy) = ((hash(cf, rf * 9.0) - 0.5) * 3.0 * drift, -(1.0 + 4.0 * hash(cf * 3.0, rf)) * drift);
                p.glyph((c0 + c) as f32 + dx, (r0 + r) as f32 + dy, ch, heat(0.72 - 0.25 * drift), b, b > 0.5);
            }
        }
    }
}

fn sunset(p: &mut Pen, rest: bool, part: f32) {
    let (hz, sx, big) = (ROWS - 6, COLS as f32 / 2.0, 3.1);
    let h_row = hz as f32;
    // the sun's middle: set by the end of the round
    let sy = if rest { 99.0 } else { 2.5 + (h_row + big * 0.95 - 2.5) * part.powf(1.15) };
    let rise = if rest { 0.0 } else { smooth(0.0, 0.025, part) };
    // the horizon's glow grows near the end, and lingers on the break
    let glow = if rest { 1.0 - smooth(0.0, 1.0, part) * 0.85 } else { smooth(0.6, 1.0, part) };
    let shape = p.cw / (LINE * p.d);
    let t = p.now;
    for r in 0..ROWS {
        for c in 0..COLS {
            let (cf, rf) = (c as f32, r as f32);
            let away = cf - sx;
            let dist = (away * shape).hypot(rf - sy);
            let (mut b, mut h, mut ch) = (0.0, 0.6, None);
            if r < hz {
                let disc = smooth(big + 0.6, big - 0.4, dist);
                let halo = if dist > big { 0.5 * (-(dist - big) / 1.6).exp() } else { 0.0 };
                b += (disc * 1.05 + halo) * rise;
                h = 0.55 + if rest { 0.0 } else { 0.4 * (1.0 - part) } + disc * 0.2;
                // the afterglow: a band along the horizon, widest under where the sun went
                let across = (-(away / (COLS as f32 * 0.42)).powi(2)).exp();
                let up = h_row - rf;
                let deep = if rest { 3.2 - 1.6 * part } else { 1.8 };
                let band = glow * across * (-up / deep).exp() * 1.05;
                if band > b {
                    (b, h) = (band, 0.35 + 0.35 * across);
                }
                if rest && up > 3.0 && hash(cf * 17.0, rf * 31.0) > 0.975 {
                    let twinkle = 0.5 + 0.5 * (t * 1.3 + cf * rf).sin();
                    let star = smooth(0.1 + hash(cf, rf) * 0.5, 0.6 + hash(cf, rf) * 0.4, part) * (0.35 + 0.35 * twinkle);
                    if star > b {
                        (b, h, ch) = (star, 0.85, Some(if star > 0.5 { '*' } else { '+' }));
                    }
                }
            } else if r == hz {
                b = 0.18 + 0.6 * glow * (-(away / (COLS as f32 * 0.3)).powi(2)).exp();
                ch = Some('_');
            } else {
                // water: a broken reflection
                let wave = vnoise(cf * 0.5 + t * 0.4, rf * 1.3);
                let under = (-(away / (2.2 + (rf - h_row) * 0.6)).powi(2)).exp();
                let source = if rest { 0.6 * glow } else { rise * (0.35 + 0.5 * smooth(0.5, 1.0, part)) };
                if wave > 0.55 {
                    b = source * under * 0.9 * (-(rf - h_row) / 4.0).exp();
                }
                (h, ch) = (0.5, Some('~'));
            }
            p.put(c, r, b, h, ch);
        }
    }
}

fn ember(p: &mut Pen, rest: bool, part: f32) {
    let (cx, cy, big) = (COLS as f32 / 2.0, ROWS as f32 * 0.58, 4.2);
    let hot = if rest { 0.18 * (1.0 - smooth(0.0, 0.3, part)) } else { (1.0 - 0.82 * part) * smooth(0.0, 0.02, part) };
    let shape_x = p.cw / (LINE * p.d);
    let t = p.now;
    for r in 0..ROWS {
        for c in 0..COLS {
            let (cf, rf) = (c as f32, r as f32);
            let dist = ((cf - cx) * shape_x).hypot((rf - cy) * 1.25);
            let shape = smooth(big + 0.8, big - 1.2, dist + (vnoise(cf * 0.6, rf * 0.6) - 0.5) * 2.2);
            if shape <= 0.01 {
                p.put(c, r, 0.22 * hot * (-(dist - big) / 2.2).exp(), 0.35 + 0.3 * hot, None);
                continue;
            }
            let flicker = vnoise(cf * 0.45 + t * 0.7, rf * 0.45 - t * 0.5);
            let core = smooth(big, 0.0, dist);
            let mut b = shape * (0.25 + hot * (0.55 + 0.6 * core) * (0.7 + 0.5 * flicker));
            let mut h = 0.25 + hot * (0.35 + 0.5 * core) + 0.1 * flicker;
            let mut ch = None;
            if rest {
                // ash, with a last glint here and there
                (b, h) = (shape * (0.16 + 0.08 * hash(cf, rf)), 0.08);
                ch = Some(if hash(cf * 3.0, rf) < 0.5 { '.' } else { ':' });
                let glint = if hash(cf * 7.0, rf * 5.0) > 0.93 { (1.0 - smooth(0.0, 0.7, part)) * (0.5 + 0.5 * (t * 2.0 + cf).sin()) } else { 0.0 };
                if glint > 0.1 {
                    (b, h, ch) = (0.3 + 0.5 * glint, 0.55, Some('*'));
                }
            }
            p.put(c, r, b, h, ch);
        }
    }
    if rest {
        return;
    }
    // sparks rise now and then, more while it's hot: one may start every third of a second
    let first = (t * 3.0).floor();
    for k in 0..7 {
        let n = first - k as f32;
        let age = t - n / 3.0;
        if age > 2.2 || hash(n, 5.0) > hot {
            continue;
        }
        let x = cx + (hash(n, 1.0) - 0.5) * 4.0 + (age * 3.0 + hash(n, 2.0) * 6.0).sin() * 0.8;
        let y = cy - 2.0 - age * (2.0 + hash(n, 3.0) * 2.0);
        p.glyph(x, y, if age < 0.6 { '*' } else { '\'' }, heat(0.75), 0.9 * (1.0 - age / 2.2), true);
    }
}

#[cfg(test)]
mod tests {
    use super::super::draw::Type;
    use super::*;
    use serde_json::json;

    fn told(phase: &str, left: f64) -> Value {
        json!({ "on": true, "phase": phase, "round": 1, "held": 2, "ends": epoch_ms() + left, "left": left, "total": 1_500_000.0, "shows": "pet", "companion": "ember", "pet": "headphones", "main": 0 })
    }

    #[test]
    fn the_time_is_said_and_a_change_of_phase_is_announced() {
        let mut f = Focus::default();
        f.told(&told("focus", 1_497_000.0));
        assert_eq!(f.said(false), "focus 24:57 · 2 held");
        f.told(&told("break", 300_000.0));
        assert_eq!(f.said(false), "break time");
        // paused: it stands still
        let mut v = told("focus", 60_000.0);
        v["ends"] = Value::Null;
        let mut f = Focus::default();
        f.told(&v);
        assert_eq!(f.said(true), "focus 01:00 · paused");
    }

    /// How much light a scene has
    fn light(which: &str, rest: bool, part: f32) -> f32 {
        let mut ty = Type::default();
        super::super::with_tools(&mut ty, |t| scene(t, which, rest, part, 12.0, 1.0).bitmap.px.chunks_exact(4).map(|p| p[1]).sum())
    }

    #[test]
    fn a_companion_shows_how_far_the_round_is() {
        // the ember cools, and is all but out on the break
        assert!(light("ember", false, 0.1) > light("ember", false, 0.9) * 1.3);
        assert!(light("ember", false, 0.9) > light("ember", true, 0.9));
        // decode: the settled word is brighter than the noise; gone by the break's end
        assert!(light("decode", false, 1.0) > light("decode", false, 0.05));
        assert!(light("decode", true, 0.99) < light("decode", true, 0.05) * 0.2);
        // the sun is up, then under the horizon
        assert!(light("sunset", false, 0.3) > light("sunset", true, 0.95));
    }
}
