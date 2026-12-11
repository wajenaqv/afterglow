//! The edge's job segments (edge.rs draws them over its lights): one hairline
//! per job along the edge, so several jobs at once can be told apart. Never
//! thick, and no words on the edge itself.
//!
//! Where they go (CSS px; W the edge's length, m the margin, g the gap):
//!   length  L = (W − 2m − (N−1)·g) / N
//!   start   x = m + i·(L + g)
//! in the order they're given (the app sends them oldest start first), so a
//! job never changes places with another. No segment is shorter than MIN:
//! past `most(W)` jobs the last segment, drawn dashed, stands for "+k". When
//! a job leaves, the others glide to their new places.
//!
//! A running job's segment is dim, and a glint travels along it, left to
//! right, like light down a wire: it is working. The others (needs you,
//! failed, done) are bright and only breathe.
//!
//! The cursor (the strips take no mouse events; the app tells them where it
//! is): over a segment, a small tag beside the cursor says at once which job
//! it is and its state ("drift · failed"). Resting on it for DWELL seconds
//! dismisses that one segment, a fill running along it for the last part of
//! that second; moving on
//! sooner dismisses nothing, so sweeping along the edge reads them all.

use crate::edge::{white, Canvas, Item};
use crate::overlay::draw::{self, Bitmap, Style, Type};

/// From the ends of the edge to the first and last segment
pub const MARGIN: f64 = 24.0;
/// Between two segments
pub const GAP: f64 = 8.0;
/// No segment is shorter
pub const MIN: f64 = 120.0;
/// A hairline: this thick, and a faint row beyond it to soften it
const THICK: f64 = 2.0;
/// How far in from the edge the cursor still reads a segment
const REACH: f64 = 24.0;
/// Seconds of resting on a segment: dismissed
pub const DWELL: f64 = 1.0;
/// The fill starts this long into a rest, so sweeping past shows only tags
const FILL_AFTER: f64 = 0.3;
/// Resting: the cursor stays within this of where it stopped
const STILL: f64 = 10.0;
/// A running segment's glint: how wide its soft bright stretch is (to each
/// side), how fast it travels (px a second; a pass takes PASS seconds at
/// least and at most, whatever the segment's length) and how long it waits
/// before the next pass
const GLINT: f64 = 34.0;
const GLINT_SPEED: f64 = 300.0;
const PASS: (f64, f64) = (1.4, 4.0);
const GLINT_REST: f64 = 2.0;
/// The tag's text size
const TAG_PX: f32 = 12.0;
/// The tag's name is cut to this width
const TAG_NAME: f32 = 240.0;
const BLACK: draw::Rgb = [0.0, 0.0, 0.0];
/// The tag's words, and the "+k" segment
const PALE: draw::Rgb = [232.0, 238.0, 235.0];

/// How many segments fit along `span`
pub fn most(span: f64) -> usize {
    ((span - 2.0 * MARGIN + GAP) / (MIN + GAP)).floor().max(1.0) as usize
}

/// Where `n` segments go along `span`: each one's start and length
pub fn slots(span: f64, n: usize) -> Vec<(f64, f64)> {
    let n = n.max(1);
    let len = ((span - 2.0 * MARGIN - (n - 1) as f64 * GAP) / n as f64).max(1.0);
    (0..n).map(|i| (MARGIN + i as f64 * (len + GAP), len)).collect()
}

/// Where the glint is along a running segment `len` long at `now` ms (from
/// its start; it comes in from before the start and leaves past the end),
/// or None in the wait between two passes. `phase` (0..1) sets each
/// segment's own beat, so they don't all run in step.
fn glint(now: f64, len: f64, phase: f64) -> Option<f64> {
    let pass = (len / GLINT_SPEED).clamp(PASS.0, PASS.1);
    let round = pass + GLINT_REST;
    let t = (now / 1000.0 + phase * round) % round;
    (t < pass).then(|| -2.0 * GLINT + (len + 4.0 * GLINT) * t / pass)
}

/// A job's state in the tag's words
fn word(kind: &str) -> &str {
    match kind {
        "needs" => "needs you",
        other => other,
    }
}

/// The strip and the side its light lies on: u runs along the edge, v inward
pub struct Frame<'a> {
    pub side: &'a str,
    /// the strip's size, CSS px
    pub w: f64,
    pub h: f64,
}

impl Frame<'_> {
    fn flat(&self) -> bool {
        self.side == "top" || self.side == "bottom"
    }
    pub fn span(&self) -> f64 {
        if self.flat() { self.w } else { self.h }
    }
    /// A point of the strip as (along, inward)
    fn uv(&self, (x, y): (f64, f64)) -> (f64, f64) {
        match self.side {
            "bottom" => (x, self.h - y),
            "top" => (x, y),
            "left" => (y, x),
            _ => (y, self.w - x),
        }
    }
    /// A box along the edge as x0, y0, x1, y1
    fn rect(&self, u0: f64, u1: f64, v0: f64, v1: f64) -> [f64; 4] {
        match self.side {
            "bottom" => [u0, self.h - v1, u1, self.h - v0],
            "top" => [u0, v0, u1, v1],
            "left" => [v0, u0, v1, u1],
            _ => [self.w - v1, u0, self.w - v0, u1],
        }
    }
}

struct Seg {
    source: String,
    name: String,
    kind: String,
    col: [f64; 3],
    to: [f64; 3],
    /// where it is now (it glides to its place)
    x: f64,
    len: f64,
    placed: bool,
    amp: f64,
    pop: f64,
    /// how far the rest has filled it, 0..1
    fill: f64,
    /// the cursor has been off it since it came, and came to it (not the
    /// segment to a cursor that lay still)
    away: bool,
    /// the cursor was on it in the last frame
    under: bool,
    gone: bool,
    /// one of the "+k": not drawn
    folded: bool,
    /// its glint's own beat, 0..1
    phase: f64,
}

/// The cursor stopped here, on this segment, then
struct Rest {
    source: String,
    at: (f64, f64),
    since: f64,
}

/// What the cursor is over
enum Over {
    Job(usize),
    More,
}

#[derive(Default)]
pub struct Segs {
    segs: Vec<Seg>,
    rest: Option<Rest>,
    /// Dismissed here (source, state): not shown again in that state, even
    /// if the app, a moment behind, still lists it
    dismissed: Vec<(String, String)>,
    /// the "+k" segment: how many it stands for, how lit it is, where it is
    more: usize,
    more_amp: f64,
    more_at: (f64, f64),
    over: Option<Over>,
    /// where the cursor was in the last frame
    cursor: Option<(f64, f64)>,
    /// the tag as last drawn: what it said (and its colour, its scale), and its picture
    tag: Option<(String, Bitmap)>,
    font: Option<Type>,
}

/// What a step found
pub struct Step {
    /// dismissed by resting on them
    pub seen: Vec<String>,
    /// something is moving: draw again soon
    pub busy: bool,
    /// a glint is on its way along a running segment: draw again, less often
    /// (it is soft and slow; in the wait between two passes nothing moves)
    pub glint: bool,
}

const NOTHING: [usize; 4] = [usize::MAX, usize::MAX, 0, 0];

fn union(a: [usize; 4], b: [usize; 4]) -> [usize; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

impl Segs {
    pub fn is_empty(&self) -> bool {
        self.segs.is_empty() && self.more_amp < 0.01
    }

    /// The jobs to show, oldest start first
    pub fn set(&mut self, jobs: &[Item]) {
        self.dismissed.retain(|(source, kind)| jobs.iter().any(|j| j.source == *source && j.kind == *kind));
        let mut old = std::mem::take(&mut self.segs);
        for j in jobs {
            if self.dismissed.iter().any(|(source, kind)| *source == j.source && *kind == j.kind) {
                continue;
            }
            let to = j.colour.map(f64::from);
            match old.iter().position(|s| s.source == j.source && !s.gone) {
                Some(i) => {
                    let mut s = old.remove(i);
                    (s.to, s.name) = (to, j.name.clone());
                    if s.kind != j.kind {
                        // news: it swells, and a cursor parked on it isn't looking at it
                        (s.kind, s.pop, s.fill, s.away) = (j.kind.clone(), 1.0, 0.0, false);
                    }
                    self.segs.push(s);
                }
                None => self.segs.push(Seg { phase: j.source.bytes().map(|b| b as u32).sum::<u32>() as f64 * 0.37 % 1.0, source: j.source.clone(), name: j.name.clone(), kind: j.kind.clone(), col: to, to, x: 0.0, len: 0.0, placed: false, amp: 0.0, pop: 1.0, fill: 0.0, away: false, under: false, gone: false, folded: false }),
            }
        }
        // the rest have left: they fade where they are
        for mut s in old {
            s.gone = true;
            self.segs.push(s);
        }
    }

    pub fn pop(&mut self, source: &str) {
        for s in self.segs.iter_mut().filter(|s| s.source == source && !s.gone) {
            s.pop = 1.0;
        }
    }

    /// Moves everything on by `dt` seconds to `now` (ms). `mouse` is the
    /// cursor in the strip (CSS px), `showing` whether the strip is on view.
    pub fn step(&mut self, dt: f64, now: f64, f: &Frame, mouse: Option<(f64, f64)>, showing: bool, still: bool) -> Step {
        let mut busy = false;
        // where each goes
        let live: Vec<usize> = (0..self.segs.len()).filter(|&i| !self.segs[i].gone).collect();
        let cap = most(f.span());
        let shown = if live.len() > cap { cap - 1 } else { live.len() };
        let places = slots(f.span(), live.len().min(cap));
        for (k, &i) in live.iter().enumerate() {
            let s = &mut self.segs[i];
            let (x, len) = places[k.min(places.len() - 1)];
            s.folded = k >= shown;
            if !s.placed || still {
                (s.x, s.len, s.placed) = (x, len, true);
            } else {
                let ease = (dt * 8.0).min(1.0);
                s.x += (x - s.x) * ease;
                s.len += (len - s.len) * ease;
            }
            busy |= (x - s.x).abs() > 0.5 || (len - s.len).abs() > 0.5;
        }
        self.more = live.len() - shown;
        if self.more > 0 {
            self.more_at = places[places.len() - 1];
        }
        let more_goal = if self.more > 0 { 1.0 } else { 0.0 };
        self.more_amp += (more_goal - self.more_amp) * (dt * 4.0).min(1.0);
        busy |= (more_goal - self.more_amp).abs() > 0.03;

        // the cursor
        let at = mouse.map(|m| f.uv(m)).filter(|&(_, v)| showing && (0.0..REACH).contains(&v));
        let on = |x: f64, len: f64| at.is_some_and(|(u, _)| u >= x - GAP / 2.0 && u < x + len + GAP / 2.0);
        let mut rest = self.rest.take();
        let mut seen = Vec::new();
        let mut glinting = false;
        // did the cursor move since the last frame?
        let lay_still = match (mouse, self.cursor) {
            (Some(a), Some(b)) => (a.0 - b.0).hypot(a.1 - b.1) < 0.5,
            _ => false,
        };
        self.cursor = mouse;
        for s in self.segs.iter_mut() {
            for k in 0..3 {
                s.col[k] += (s.to[k] - s.col[k]) * (dt * 3.0).min(1.0);
            }
            let goal = if s.gone || s.folded { 0.0 } else { 1.0 };
            s.amp += (goal - s.amp) * (dt * if s.gone { 5.0 } else { 3.0 }).min(1.0);
            s.pop *= (-dt / 1.6).exp();
            let under = !s.gone && !s.folded && on(s.x, s.len);
            if !under {
                s.away = true;
            } else if !s.under && lay_still {
                // the segment came to the cursor (the others closed up, or
                // it is new), not the cursor to it: that isn't looking at it
                s.away = false;
            }
            s.under = under;
            if !(under && s.amp > 0.5) {
                s.fill = (s.fill - dt * 4.0).max(0.0);
            } else {
                if s.away {
                    let here = mouse.unwrap_or_default();
                    let resting = rest.as_ref().is_some_and(|r| r.source == s.source && (r.at.0 - here.0).hypot(r.at.1 - here.1) <= STILL);
                    if !resting {
                        rest = Some(Rest { source: s.source.clone(), at: here, since: now });
                    }
                    let since = rest.as_ref().map_or(now, |r| r.since);
                    s.fill = (((now - since) / 1000.0 - FILL_AFTER) / (DWELL - FILL_AFTER)).clamp(0.0, 1.0);
                    if s.fill >= 1.0 {
                        s.gone = true;
                        seen.push(s.source.clone());
                        self.dismissed.push((s.source.clone(), s.kind.clone()));
                    }
                }
            }
            busy |= s.pop > 0.05 || s.fill > 0.0 || (goal - s.amp).abs() > 0.03;
            glinting |= !still && showing && s.kind == "running" && s.amp > 0.01 && glint(now, s.len, s.phase).is_some();
        }
        self.segs.retain(|s| !(s.gone && s.amp < 0.01));
        // (indexes moved if any were dropped: look again)
        self.over = self.segs.iter().position(|s| !s.gone && !s.folded && s.amp > 0.5 && on(s.x, s.len)).map(Over::Job);
        if self.over.is_none() && self.more_amp > 0.5 && on(self.more_at.0, self.more_at.1) {
            self.over = Some(Over::More);
        }
        // only a rest on a segment counts on
        self.rest = rest.filter(|r| self.segs.iter().any(|s| s.source == r.source && !s.gone && on(s.x, s.len)));
        Step { seen, busy, glint: glinting }
    }

    /// Draws the segments and the tag. `level` is how strong the edge is
    /// (its setting, and its fading in and out), `shown` the fading alone.
    /// Returns the box it drew in (physical px: x0, y0, x1, y1).
    pub fn draw(&mut self, c: &mut Canvas, f: &Frame, level: f64, shown: f64, now: f64, mouse: Option<(f64, f64)>, still: bool) -> [usize; 4] {
        let mut drawn = NOTHING;
        for s in &self.segs {
            if s.amp < 0.01 {
                continue;
            }
            // running: dim and steady; the rest breathe slowly
            let glow = match s.kind.as_str() {
                "running" => 0.42,
                _ if still => 0.85,
                _ => 0.82 + 0.1 * (now / 1000.0 * (std::f64::consts::TAU / 6.0) + s.x * 0.01).sin() + s.pop * 0.25,
            };
            let a = (s.amp * level * glow).min(1.0);
            drawn = union(drawn, bar(c, f, s.x, s.x + s.len, 0.0, THICK, s.col, a));
            drawn = union(drawn, bar(c, f, s.x, s.x + s.len, THICK, THICK + 1.0, s.col, a * 0.3));
            if let (true, false, Some(at)) = (s.kind == "running", still, glint(now, s.len, s.phase)) {
                // a soft bright stretch, in steps of 3 px
                let (from, to) = ((at - 2.0 * GLINT).max(0.0), (at + 2.0 * GLINT).min(s.len));
                let mut u = from;
                while u < to {
                    let next = (u + 3.0).min(to);
                    let near = (-((u + next) / 2.0 - at).powi(2) / (GLINT * GLINT)).exp();
                    drawn = union(drawn, bar(c, f, s.x + u, s.x + next, 0.0, THICK, white(s.col), (s.amp * level * near).min(1.0)));
                    u = next;
                }
            }
            if s.fill > 0.0 {
                drawn = union(drawn, bar(c, f, s.x, s.x + s.len * s.fill, 0.0, THICK, white(s.col), (s.amp * shown).min(1.0)));
            }
        }
        if self.more_amp > 0.01 {
            // "+k": dashes, in no job's colour
            let (x, len) = self.more_at;
            let a = (self.more_amp * level * 0.6).min(1.0);
            let mut u = x;
            while u < x + len {
                drawn = union(drawn, bar(c, f, u, (u + 6.0).min(x + len), 0.0, THICK, PALE.map(f64::from), a));
                u += 12.0;
            }
        }
        let said = match (&self.over, mouse) {
            (Some(Over::Job(i)), Some(m)) => self.segs.get(*i).map(|s| (s.name.clone(), word(&s.kind).to_string(), s.col, m)),
            (Some(Over::More), Some(m)) => Some((format!("+{}", self.more), "more jobs".to_string(), PALE.map(f64::from), m)),
            _ => None,
        };
        if let Some((name, state, col, m)) = said {
            drawn = union(drawn, self.tag(c, f, &name, &state, col, m, shown.min(1.0)));
        }
        drawn
    }

    /// The tag beside the cursor: "name · state" in a small dark box with a
    /// line round it in the job's colour
    #[allow(clippy::too_many_arguments)]
    fn tag(&mut self, c: &mut Canvas, f: &Frame, name: &str, state: &str, col: [f64; 3], mouse: (f64, f64), alpha: f64) -> [usize; 4] {
        let dpr = c.dpr as f32;
        let colour = col.map(|k| k.round() as f32);
        let key = format!("{name}\n{state}\n{colour:?}\n{dpr}");
        if !self.tag.as_ref().is_some_and(|(k, _)| *k == key) {
            let font = self.font.get_or_insert_with(Type::default);
            let px = TAG_PX * dpr;
            let line = (px * 1.6).round();
            let pad = (7.0 * dpr).round();
            let name = font.fitted(name, px, false, TAG_NAME * dpr);
            let left = format!("{name} · ");
            let wide = font.width(&left, px, false) + font.width(state, px, false);
            let (w, h) = ((wide + pad * 2.0).ceil() + 2.0, line + (4.0 * dpr).round() + 2.0);
            let mut cv = draw::Canvas::new(w as usize, h as usize);
            cv.ink.round_rect(0.0, 0.0, w, h, 4.0 * dpr, colour, 0.6);
            cv.ink.round_rect(1.0, 1.0, w - 1.0, h - 1.0, 3.0 * dpr, BLACK, 1.0);
            let top = 1.0 + (2.0 * dpr).round();
            let pen = font.text(&mut cv, &left, 1.0 + pad, top, line, &Style::new(px, PALE));
            font.text(&mut cv, state, pen, top, line, &Style::new(px, draw::mix(colour, draw::WHITE, 0.25)));
            self.tag = Some((key, cv.finish(0.0)));
        }
        let Some((_, picture)) = self.tag.as_ref() else { return NOTHING };
        // beside the cursor, on the side away from the edge, and inside the strip
        let (w, h) = (picture.w as f64 / c.dpr, picture.h as f64 / c.dpr);
        let (x, y) = match f.side {
            "bottom" => (mouse.0 + 12.0, mouse.1 - 12.0 - h),
            "top" => (mouse.0 + 12.0, mouse.1 + 20.0),
            "left" => (mouse.0 + 18.0, mouse.1 - h - 6.0),
            _ => (mouse.0 - 18.0 - w, mouse.1 - h - 6.0),
        };
        let x = x.min(f.w - w - 2.0).max(2.0);
        let y = y.min(f.h - h - 2.0).max(2.0);
        blit(c, picture, (x * c.dpr).round() as i64, (y * c.dpr).round() as i64, alpha)
    }
}

/// A box along the edge in one colour, laid over what's there; its ends
/// cover the pixels they fall in partly. Returns the box it touched.
#[allow(clippy::too_many_arguments)]
fn bar(c: &mut Canvas, f: &Frame, u0: f64, u1: f64, v0: f64, v1: f64, col: [f64; 3], a: f64) -> [usize; 4] {
    if a <= 0.003 || u1 <= u0 {
        return NOTHING;
    }
    let [x0, y0, x1, y1] = f.rect(u0, u1, v0, v1).map(|k| k * c.dpr);
    let (x0, y0) = (x0.max(0.0), y0.max(0.0));
    let (x1, y1) = (x1.min(c.w as f64), y1.min(c.h as f64));
    if x1 <= x0 || y1 <= y0 {
        return NOTHING;
    }
    let (px0, py0, px1, py1) = (x0.floor() as usize, y0.floor() as usize, x1.ceil() as usize, y1.ceil() as usize);
    for py in py0..py1 {
        let ky = ((py + 1) as f64).min(y1) - (py as f64).max(y0);
        for px in px0..px1 {
            let kx = ((px + 1) as f64).min(x1) - (px as f64).max(x0);
            let sa = a * kx.clamp(0.0, 1.0) * ky.clamp(0.0, 1.0);
            let p = &mut c.px[(py * c.w + px) * 4..(py * c.w + px) * 4 + 4];
            let src = [col[2] * sa, col[1] * sa, col[0] * sa, 255.0 * sa];
            for k in 0..4 {
                p[k] = (src[k] + p[k] as f64 * (1.0 - sa) + 0.5).min(255.0) as u8;
            }
        }
    }
    [px0, py0, px1, py1]
}

/// A picture laid over the strip with its top-left at (x, y) physical px
fn blit(c: &mut Canvas, picture: &Bitmap, x: i64, y: i64, alpha: f64) -> [usize; 4] {
    let mut drawn = NOTHING;
    for row in 0..picture.h {
        let py = y + row as i64;
        if py < 0 || py >= c.h as i64 {
            continue;
        }
        for col in 0..picture.w {
            let px = x + col as i64;
            if px < 0 || px >= c.w as i64 {
                continue;
            }
            let s = &picture.px[(row * picture.w + col) * 4..(row * picture.w + col) * 4 + 4];
            let sa = s[3] as f64 * alpha;
            if sa <= 0.0 {
                continue;
            }
            let i = (py as usize * c.w + px as usize) * 4;
            let p = &mut c.px[i..i + 4];
            // (the picture's colours are already times its alpha)
            let src = [s[2] as f64 * alpha, s[1] as f64 * alpha, s[0] as f64 * alpha, sa];
            for k in 0..4 {
                p[k] = (src[k] * 255.0 + p[k] as f64 * (1.0 - sa) + 0.5).min(255.0) as u8;
            }
            drawn = union(drawn, [px as usize, py as usize, px as usize + 1, py as usize + 1]);
        }
    }
    drawn
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 1000;
    const H: usize = 130;

    fn job(id: &str, kind: &str) -> Item {
        let colour = match kind {
            "failed" => [255, 70, 60],
            "needs" => [255, 190, 60],
            "running" => [190, 225, 255],
            _ => [51, 255, 153],
        };
        Item { source: format!("job:{id}"), colour, kind: kind.into(), name: id.into() }
    }

    struct Edge {
        segs: Segs,
        px: Vec<u8>,
        now: f64,
        mouse: Option<(f64, f64)>,
    }

    impl Edge {
        fn new(jobs: &[Item]) -> Edge {
            let mut e = Edge { segs: Segs::default(), px: vec![0; W * H * 4], now: 0.0, mouse: None };
            e.segs.set(jobs);
            e.run(1.0);
            e
        }
        /// Frames at 30 fps for `secs`; returns what was dismissed
        fn run(&mut self, secs: f64) -> Vec<String> {
            let f = Frame { side: "bottom", w: W as f64, h: H as f64 };
            let mut seen = Vec::new();
            for _ in 0..(secs * 30.0).round() as usize {
                self.now += 1000.0 / 30.0;
                seen.extend(self.segs.step(1.0 / 30.0, self.now, &f, self.mouse, true, false).seen);
                self.px.fill(0);
                self.segs.draw(&mut Canvas { px: &mut self.px, w: W, h: H, dpr: 1.0 }, &f, 0.8, 1.0, self.now, self.mouse, false);
            }
            seen
        }
        /// Where each job's segment is now: (name, start, length), left to right
        fn places(&self) -> Vec<(String, i64, i64)> {
            self.segs.segs.iter().filter(|s| !s.gone && !s.folded).map(|s| (s.name.clone(), s.x.round() as i64, s.len.round() as i64)).collect()
        }
        /// Is anything drawn above the hairline (the tag)?
        fn tag_shows(&self) -> bool {
            (0..H - 12).any(|y| (0..W).any(|x| self.px[(y * W + x) * 4 + 3] > 0))
        }
        fn alpha(&self, x: usize, y: usize) -> u8 {
            self.px[(y * W + x) * 4 + 3]
        }
    }

    #[test]
    fn segments_share_the_edge_by_the_formula() {
        // L = (W − 2m − (N−1)·g)/N, x = m + i·(L + g)
        assert_eq!(slots(1000.0, 1), vec![(24.0, 952.0)]);
        assert_eq!(slots(1000.0, 3), vec![(24.0, 312.0), (344.0, 312.0), (664.0, 312.0)]);
        // N_max = floor((W − 2m + g)/(Lmin + g))
        assert_eq!(most(1000.0), 7);
        assert_eq!(most(2560.0), 19);
        assert_eq!(most(1080.0), 8);
        assert_eq!(most(100.0), 1);
        // at the most, none is shorter than the least
        assert!(slots(1000.0, 7).iter().all(|&(_, len)| len >= MIN));
    }

    #[test]
    fn each_job_has_its_own_hairline_in_its_own_colour() {
        let e = Edge::new(&[job("a", "needs"), job("b", "failed"), job("c", "done")]);
        assert_eq!(e.places(), vec![("a".to_string(), 24, 312), ("b".to_string(), 344, 312), ("c".to_string(), 664, 312)]);
        // a hairline at the very edge: lit in each segment, dark in the gaps and above
        for x in [100, 500, 800] {
            assert!(e.alpha(x, H - 1) > 100, "lit at {x}");
            assert_eq!(e.alpha(x, H - 5), 0, "never thick");
        }
        assert_eq!(e.alpha(340, H - 1), 0, "a gap between two");
        assert_eq!(e.alpha(10, H - 1), 0, "the margin");
        // amber, red, green (BGRA, times alpha): the strongest channel says which
        let strongest = |x: usize| {
            let p = &e.px[((H - 1) * W + x) * 4..];
            if p[2] > p[1] && p[1] > p[0] * 2 { "amber" } else if p[2] > p[1] { "red" } else { "green" }
        };
        assert_eq!([strongest(100), strongest(500), strongest(800)], ["amber", "red", "green"]);
        assert!(!e.tag_shows(), "no words on the edge");
    }

    #[test]
    fn a_job_never_changes_places_and_the_others_close_up_when_one_leaves() {
        let all = [job("a", "running"), job("b", "running"), job("c", "running"), job("d", "running")];
        let mut e = Edge::new(&all);
        let order = |e: &Edge| e.places().iter().map(|p| p.0.clone()).collect::<Vec<_>>().join("");
        assert_eq!(order(&e), "abcd");
        // b ends and lights up: nobody moves
        let before = e.places();
        e.segs.set(&[job("a", "running"), job("b", "done"), job("c", "running"), job("d", "running")]);
        e.run(1.0);
        assert_eq!(e.places(), before);
        // b leaves: the others keep their order and glide, not jump, to wider places
        e.segs.set(&[all[0].clone(), all[2].clone(), all[3].clone()]);
        e.run(1.0 / 30.0);
        let c_at = e.places()[1].1;
        assert!(c_at < 502 && c_at > 344, "c is on its way from 502 to 344: {c_at}");
        e.run(2.0);
        assert_eq!(e.places(), vec![("a".to_string(), 24, 312), ("c".to_string(), 344, 312), ("d".to_string(), 664, 312)]);
        // a new one joins at the end
        e.segs.set(&[all[0].clone(), all[2].clone(), all[3].clone(), job("e", "running")]);
        e.run(2.0);
        assert_eq!(order(&e), "acde");
    }

    #[test]
    fn past_the_most_the_last_segment_stands_for_the_rest() {
        let jobs: Vec<Item> = (0..10).map(|i| job(&format!("j{i}"), "running")).collect();
        let mut e = Edge::new(&jobs);
        // 7 fit: six jobs, and one segment for the other four
        assert_eq!(e.places().len(), 6);
        assert_eq!(e.segs.more, 4);
        assert_eq!(e.segs.more_at, slots(1000.0, 7)[6]);
        // it is dashed: lit and dark by turns
        let x0 = e.segs.more_at.0 as usize;
        assert!(e.alpha(x0 + 2, H - 1) > 50 && e.alpha(x0 + 9, H - 1) == 0);
        // hovering it says how many, and resting on it dismisses nothing
        e.mouse = Some((e.segs.more_at.0 + 40.0, H as f64 - 4.0));
        assert!(e.run(3.0).is_empty());
        assert!(e.tag_shows());
        // enough leave: everyone has a segment again
        e.segs.set(&jobs[..7]);
        e.run(2.0);
        assert_eq!((e.places().len(), e.segs.more), (7, 0));
    }

    #[test]
    fn hovering_shows_the_tag_at_once_and_resting_a_second_dismisses_only_that_one() {
        let mut e = Edge::new(&[job("drift", "failed"), job("render", "running"), job("docs", "done")]);
        // onto the first segment: the tag is there in the very next frame
        e.mouse = Some((150.0, H as f64 - 6.0));
        assert!(e.run(1.0 / 30.0).is_empty());
        assert!(e.tag_shows());
        // resting: nothing before a second, then only that one
        assert!(e.run(0.8).is_empty(), "not before a second");
        assert_eq!(e.run(0.4), vec!["job:drift".to_string()]);
        e.run(1.0);
        assert_eq!(e.places().iter().map(|p| p.0.as_str()).collect::<Vec<_>>(), ["render", "docs"]);
        // the app, a moment behind, still lists it: it stays dismissed
        e.mouse = None;
        e.segs.set(&[job("drift", "failed"), job("render", "running"), job("docs", "done")]);
        e.run(1.0);
        assert_eq!(e.places().len(), 2);
        assert!(!e.tag_shows(), "the cursor left: no tag");
        // its state changes: that's news, it's back, in its old place
        e.segs.set(&[job("drift", "running"), job("render", "running"), job("docs", "done")]);
        e.run(1.0);
        assert_eq!(e.places()[0].0, "drift");
    }

    #[test]
    fn sweeping_along_the_edge_reads_them_all_and_dismisses_none() {
        let mut e = Edge::new(&[job("a", "needs"), job("b", "failed"), job("c", "done")]);
        // 0.7 s on each, then on; and back again
        for x in [150.0, 500.0, 800.0, 500.0, 150.0] {
            e.mouse = Some((x, H as f64 - 6.0));
            // passing: the tag, and no fill yet
            e.run(0.2);
            assert!(e.tag_shows());
            assert!(e.segs.segs.iter().all(|s| s.fill == 0.0));
            assert!(e.run(0.5).is_empty());
            assert!(e.segs.segs.iter().any(|s| s.fill > 0.3), "resting on: it fills");
        }
        // moving about within one segment isn't resting either
        for step in 0..40 {
            e.mouse = Some((60.0 + step as f64 * 6.0, H as f64 - 6.0));
            assert!(e.run(0.1).is_empty());
        }
        // away from the edge: no tag, and nothing dismissed
        e.mouse = Some((150.0, 40.0));
        assert!(e.run(2.0).is_empty());
        assert!(!e.tag_shows());
        assert_eq!(e.places().len(), 3);
    }

    #[test]
    fn a_cursor_parked_where_a_segment_appears_is_not_looking_at_it() {
        let mut e = Edge::new(&[]);
        e.mouse = Some((500.0, H as f64 - 6.0));
        e.segs.set(&[job("a", "done")]);
        assert!(e.run(3.0).is_empty());
        assert!(e.tag_shows(), "but it can read it");
        // nor at news in a segment it is parked on
        let mut e = Edge::new(&[job("a", "running")]);
        e.mouse = Some((500.0, H as f64 - 6.0));
        e.run(0.5);
        e.segs.set(&[job("a", "failed")]);
        assert!(e.run(3.0).is_empty());
    }

    #[test]
    fn it_works_on_every_side() {
        for side in ["bottom", "top", "left", "right"] {
            let (w, h) = if side == "bottom" || side == "top" { (800usize, 130usize) } else { (130, 800) };
            let f = Frame { side, w: w as f64, h: h as f64 };
            let mut px = vec![0u8; w * h * 4];
            let mut segs = Segs::default();
            segs.set(&[job("a", "done"), job("b", "failed")]);
            // the cursor comes to rest on the first, 5 px in from the edge
            let resting = Some(match side {
                "bottom" => (100.0, h as f64 - 5.0),
                "top" => (100.0, 5.0),
                "left" => (5.0, 100.0),
                _ => (w as f64 - 5.0, 100.0),
            });
            let mut seen = Vec::new();
            for i in 1..=60 {
                let now = i as f64 * 1000.0 / 30.0;
                let mouse = if i > 15 { resting } else { None };
                seen.extend(segs.step(1.0 / 30.0, now, &f, mouse, true, false).seen);
                px.fill(0);
                segs.draw(&mut Canvas { px: &mut px, w, h, dpr: 1.0 }, &f, 0.8, 1.0, now, mouse, false);
            }
            assert_eq!(seen, vec!["job:a".to_string()], "{side}");
            // the second one's hairline lies on that side
            let at = |x: usize, y: usize| px[(y * w + x) * 4 + 3];
            let lit = match side {
                "bottom" => at(600, h - 1),
                "top" => at(600, 0),
                "left" => at(0, 600),
                _ => at(w - 1, 600),
            };
            assert!(lit > 100, "{side}: {lit}");
        }
    }
    #[test]
    fn a_running_job_has_a_glint_travelling_along_it_and_the_others_do_not() {
        let mut e = Edge::new(&[job("render", "running"), job("docs", "done")]);
        // the brightest point of the running segment (24..496), frame by frame
        let brightest = |e: &Edge| (24..496).max_by_key(|&x| e.alpha(x, H - 1)).map(|x| (x, e.alpha(x, H - 1))).unwrap();
        let (mut passes, mut last, mut dim) = (0, None::<usize>, false);
        for _ in 0..(8.0 * 30.0) as usize {
            e.run(1.0 / 30.0);
            let (x, a) = brightest(&e);
            // (its dim level, taken where the glint isn't)
            let resting = (24..496).map(|x| e.alpha(x, H - 1)).min().unwrap();
            if a as u32 > resting as u32 + 40 {
                // it only ever moves to the right; starting again at the left is a new pass
                match last {
                    Some(before) if x + 60 < before => passes += 1,
                    Some(before) => assert!(x + 3 >= before, "it went back: {before} -> {x}"),
                    None => passes += 1,
                }
                last = Some(x);
            } else {
                dim = true;
            }
            // the finished job's segment is as it was: no glint
            let done: Vec<u8> = (520..960).map(|x| e.alpha(x, H - 1)).collect();
            assert!(done.iter().max().unwrap() - done.iter().min().unwrap() < 6);
        }
        assert!((2..=4).contains(&passes), "{passes} passes in 8 s");
        assert!(dim, "and it waits between two");
        // the glint's place: in from the left, out at the right, then a wait
        assert!(glint(0.0, 472.0, 0.0).unwrap() < 0.0);
        assert!(glint(1500.0, 472.0, 0.0).unwrap() > 472.0);
        assert_eq!(glint(2000.0, 472.0, 0.0), None);
        assert_eq!(glint(3500.0, 472.0, 0.0), None);
        assert!(glint(3600.0, 472.0, 0.0).is_some(), "the next pass");
        // when the system asks for less motion it stays still, and nothing keeps drawing
        let f = Frame { side: "bottom", w: W as f64, h: H as f64 };
        let mut segs = Segs::default();
        segs.set(&[job("render", "running")]);
        // (once it has settled in: a new segment swells for a few seconds)
        for i in 1..=240 {
            segs.step(1.0 / 30.0, i as f64 * 33.3, &f, None, true, true);
        }
        let resting = segs.step(1.0 / 30.0, 8100.0, &f, None, true, true);
        assert!(!resting.busy && !resting.glint);
        // moving: it wants frames while a glint is on its way, and none for it in the wait between
        let wants: Vec<bool> = (0..120).map(|i| segs.step(1.0 / 30.0, 8133.0 + i as f64 * 33.3, &f, None, true, false)).map(|s| s.glint && !s.busy).collect();
        assert!(wants.contains(&true) && wants.contains(&false));
    }
}
