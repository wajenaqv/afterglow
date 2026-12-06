//! Star trails (src/wallpapers/startrails.js, its default "glide" look): a long
//! exposure of the night sky over mountain silhouettes. Every star turns
//! slowly around the pole star; sixty leave a trail, a chain of characters laid
//! along its arc (`- \ | /` by the arc's direction, thinning into `.` specks at
//! the tail), every one at its true position, so the whole sky turns smoothly.
//! Two ridges of mountains along the bottom, in characters on the grid.
//!
//! Reactions: a new message lights one star's trail in the app's colour, which
//! fades back over the afterglow; every waiting app is a star whose trail
//! glows in its colour until the cursor rests on the star; a flash brightens
//! every trail.

use super::sprites::{Corner, Kept, Layer, Sprite, Sprites};
use super::techy::{Rgb, mixc, rgb64};
use super::{Device, Look, Opts, Out, Painter, Target};
use crate::cpu::Frame;
use crate::apps::{Apps, Fresh};
use crate::gpu::{Dims, FONT_REGULAR, FontSize, Gpu};
use crate::noise::{Seeded, hash};
use std::f64::consts::{PI, TAU};

const RATE: f64 = 0.02; // radians per second the sky turns (a turn in about five minutes)
const NSTARS: usize = 380;
const NTRAILS: usize = 60;
const GAP: f64 = 1.6; // characters this many cells apart along a trail
const SPECK: f64 = 0.3; // below this light a trail breaks up into scattered `.` specks

struct Star {
    r: f64,
    /// its bearing round the pole at t = 0
    b: f64,
    /// how bright
    e: f64,
    ph: f64,
    col: Rgb,
    /// radians of arc its trail covers (0: none)
    trail: f64,
}

/// A trail lit by a message
struct Lit {
    star: usize,
    colour: Rgb,
    t0: f64,
    tau: f64,
}

struct StarTrails {
    sprites: Sprites,
    bg: Rgb,
    pole_col: Rgb,
    /// the pole, in screen heights
    pole: (f64, f64),
    aspect: f64,
    stars: Vec<Star>,
    /// the sky's lower edge per character column, in rows
    sky: Vec<f64>,
    // the mountains, made once: the haze and far rock, its characters, the near rock, its characters
    rock: Kept<Corner>,
    rock_chars: Kept<Sprite>,
    far_rock: u32,
    all_rock: u32,
    far_chars: u32,
    all_chars: u32,
    // reactions
    fresh: Fresh,
    lit: Vec<Lit>,
    /// which star each waiting app has
    lanterns: Vec<(String, usize)>,
}

fn f4(c: Rgb, a: f64) -> [f32; 4] {
    // a canvas colour: whole bytes
    let q = |v: f64| ((v.clamp(0.0, 1.0) * 255.0).round() / 255.0) as f32;
    [q(c[0]), q(c[1]), q(c[2]), a.clamp(0.0, 1.0) as f32]
}

/// A ridge: its height per character column in rows, from key points and three octaves of seeded noise
fn ridge(keys: &[(f64, f64)], amp: f64, seed: i32, cols: usize, h: f64, ch: f64) -> Vec<f64> {
    let mut r = Seeded::new(seed);
    let octaves: Vec<(f64, Vec<f64>)> = [(22, 0.74), (47, 0.3), (91, 0.18)].iter().map(|&(n, w)| (w, (0..n).map(|_| r.next() * 2.0 - 1.0).collect())).collect();
    (0..cols)
        .map(|c| {
            let u = c as f64 / (cols.max(2) - 1) as f64;
            let mut j = 0;
            while j < keys.len() - 2 && keys[j + 1].0 < u {
                j += 1;
            }
            let ((u0, y0), (u1, y1)) = (keys[j], keys[j + 1]);
            let mut y = y0 + (y1 - y0) * ((u - u0) / (u1 - u0)).clamp(0.0, 1.0);
            for (w, v) in &octaves {
                let p = u * (v.len() - 1) as f64;
                let k = (p.floor() as usize).min(v.len() - 2);
                y += amp * w * (v[k] + (v[k + 1] - v[k]) * (p - k as f64)) / 100.0;
            }
            (y * h / ch) as f32 as f64 // (the web keeps these as 32-bit floats)
        })
        .collect()
}

pub fn startrails(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    Box::new(startrails_on(Some(gpu), to, opts))
}
/// The same drawn on the CPU
pub fn startrails_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(Box::new(startrails_on(None, to, opts)))
}

fn startrails_on(gpu: Device, to: Target, opts: &Opts) -> StarTrails {
    // palettes.js STARTRAILS: the stars (none: each its own temperature), rock, haze, the sky
    let (star, rock, haze, bg): (Option<Rgb>, Rgb, Rgb, Rgb) = match opts.get("tint").map(String::as_str) {
        Some("warm") => (Some([1.0, 0.9, 0.78]), [0.46, 0.4, 0.36], [0.6, 0.5, 0.42], [0.02, 0.014, 0.012]),
        Some("cool") => (Some([0.75, 0.88, 1.0]), [0.34, 0.4, 0.5], [0.4, 0.5, 0.65], [0.008, 0.012, 0.024]),
        Some("green") => (Some([0.55, 1.0, 0.78]), [0.28, 0.45, 0.38], [0.3, 0.6, 0.45], [0.006, 0.016, 0.012]),
        Some("colour") => (None, [0.42, 0.43, 0.46], [0.5, 0.52, 0.58], [0.012, 0.014, 0.02]),
        _ => (Some([0.88, 0.91, 1.0]), [0.55, 0.56, 0.6], [0.5, 0.52, 0.58], [0.012, 0.014, 0.02]),
    };
    // the web's characters here: the regular weight, a line 1.05 of the font's size (not rounded to whole px)
    let mut dims = Dims::new(to.px_w, to.px_h, to.dpr, FontSize { rows: 115.0, min: 6.0, max: 11.0, line: 1.05 });
    dims.ch = dims.font_px * 1.05;
    dims.rows = (dims.h / dims.ch).ceil() as u32;
    let sprites = Sprites::new(gpu, to, dims, "-\\|/.:*+", FONT_REGULAR, 16_000);
    let (w, h, cw, ch) = (dims.w as f64, dims.h as f64, dims.cw as f64, dims.ch as f64);
    let (cols, rows) = (dims.cols as usize, dims.rows as usize);
    let aspect = w / h;

    // ---- the stars ----
    let mut r = Seeded::new(6923);
    let stars = (0..NSTARS)
        .map(|i| {
            let trail = i < NTRAILS;
            // radius: spread over the sky so the arcs fill it; a few beyond the screen's corners
            let rad = (0.002 + r.next() * 0.998).sqrt() * 1.25;
            // brightness: most stars faint, the trailed ones bright
            let e = if trail { 0.55 + 0.43 * r.next() } else { 0.08 + 0.75 * r.next().powf(3.5) };
            let (b, ph, hue) = (r.next() * TAU, r.next() * TAU, r.next());
            let col = star.unwrap_or(mixc([0.7, 0.82, 1.0], [1.0, 0.78, 0.55], hue));
            let trail = if trail { 0.3 + 0.9 * r.next() } else { 0.0 };
            r.next();
            Star { r: rad, b, e, ph, col, trail }
        })
        .collect();

    // ---- the mountains: two ridges, key points (share of the width, height as a share of the screen) ----
    let far = ridge(&[(0.0, 0.86), (0.08, 0.84), (0.15, 0.8), (0.22, 0.85), (0.3, 0.84), (0.38, 0.79), (0.45, 0.77), (0.52, 0.82), (0.6, 0.84), (0.68, 0.79), (0.75, 0.82), (0.82, 0.78), (0.9, 0.83), (1.0, 0.8)], 1.6, 138, cols, h, ch);
    let near = ridge(&[(0.0, 0.9), (0.1, 0.88), (0.2, 0.9), (0.3, 0.92), (0.42, 0.9), (0.52, 0.93), (0.6, 0.9), (0.68, 0.85), (0.74, 0.8), (0.79, 0.74), (0.84, 0.79), (0.9, 0.84), (1.0, 0.86)], 2.2, 432, cols, h, ch);
    let sky: Vec<f64> = (0..cols).map(|c| far[c].min(near[c])).collect();

    let pole = if aspect > 1.2 { (aspect * 0.6, 0.3) } else { (aspect * 0.5, 0.3) };
    let (mut flat, mut chars): (Vec<Corner>, Vec<Sprite>) = (Vec::new(), Vec::new());
    let corner = |x: f64, y: f64, c: Rgb, a: f64| Corner { p: [x as f32, y as f32], col: [(c[0] * a) as f32, (c[1] * a) as f32, (c[2] * a) as f32, a as f32] };
    // haze over the horizon: nothing down to 0.55 of the height, 0.09 from 0.9 down
    let band = |flat: &mut Vec<Corner>, y0: f64, a0: f64, y1: f64, a1: f64| {
        flat.extend([corner(0.0, y0, haze, a0), corner(w, y0, haze, a0), corner(0.0, y1, haze, a1), corner(0.0, y1, haze, a1), corner(w, y0, haze, a0), corner(w, y1, haze, a1)]);
    };
    band(&mut flat, h * 0.55, 0.0, h * 0.9, 0.09);
    band(&mut flat, h * 0.9, 0.09, h, 0.09);
    // and a faint pool of light round the pole
    let (px, py, pr) = (pole.0 * h, pole.1 * h, h * 0.45);
    for k in 0..64 {
        let (a0, a1) = (k as f64 / 64.0 * TAU, (k + 1) as f64 / 64.0 * TAU);
        flat.extend([corner(px, py, haze, 0.05), corner(px + pr * a0.cos(), py + pr * a0.sin(), haze, 0.0), corner(px + pr * a1.cos(), py + pr * a1.sin(), haze, 0.0)]);
    }
    let grain = |c: usize, r: usize| hash(c as i32, r as i32, 71);
    let range = |flat: &mut Vec<Corner>, chars: &mut Vec<Sprite>, profile: &[f64], colour: Rgb, strength: f64| {
        // the rock, opaque, so it hides the trails behind it (smooth: only the characters keep to the grid)
        let fill = [bg[0] * 1.2, bg[1] * 1.2, bg[2] * 1.2];
        let mut top = vec![(0.0, profile[0] * ch)];
        top.extend((0..cols).map(|c| ((c as f64 + 0.5) * cw, profile[c] * ch)));
        top.push((w, h));
        for pair in top.windows(2) {
            let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
            flat.extend([corner(x0, y0, fill, 1.0), corner(x1, y1, fill, 1.0), corner(x0, h, fill, 1.0), corner(x0, h, fill, 1.0), corner(x1, y1, fill, 1.0), corner(x1, h, fill, 1.0)]);
        }
        for c in 0..cols {
            let top = (profile[c] + 0.5).floor().max(0.0) as usize;
            for r in top..rows {
                let (depth, gr) = ((r - top) as f64, grain(c, r));
                // shaded strata, lighter just under the ridge
                let layers = (c as f64 * 0.41 + depth * 0.25).sin() + (c as f64 * 0.21 - depth * 0.44).sin();
                let light = (0.28 + 0.18 * layers + 0.18 * gr).max(0.0);
                let shade = (-depth / 13.0).exp();
                let (chr, k) = if r == top {
                    let slope = (profile[(c + 1).min(cols - 1)] - profile[c.saturating_sub(1)]) / 2.0;
                    (if slope < -0.31 { '/' } else if slope > 0.31 { '\\' } else { '-' }, (0.7 + 0.5 * gr) * strength)
                } else if depth < 6.5 && light > 0.7 {
                    ('/', 0.5 * strength)
                } else if light + gr * 0.53 > 0.71 {
                    (if gr > 0.76 { '.' } else { ':' }, light * shade * 1.2 * strength)
                } else {
                    continue;
                };
                if k > 0.03 {
                    chars.push(sprites.on_grid(c as f32, r as f32, chr, f4([colour[0] * k, colour[1] * k, colour[2] * k], 1.0)));
                }
            }
        }
    };
    range(&mut flat, &mut chars, &far, [rock[0] * 0.62, rock[1] * 0.62, rock[2] * 0.62], 0.75);
    let (far_rock, far_chars) = (flat.len() as u32, chars.len() as u32);
    range(&mut flat, &mut chars, &near, rock, 1.0);

    StarTrails {
        bg,
        pole_col: mixc(star.unwrap_or([0.95, 0.96, 1.0]), [1.0, 1.0, 1.0], 0.3),
        pole,
        aspect,
        stars,
        sky,
        rock: sprites.keep_triangles(gpu, &flat),
        rock_chars: sprites.keep_sprites(gpu, &chars),
        far_rock,
        all_rock: flat.len() as u32,
        far_chars,
        all_chars: chars.len() as u32,
        sprites,
        fresh: Fresh::default(),
        lit: Vec::new(),
        lanterns: Vec::new(),
    }
}

impl StarTrails {
    /// Where a star is, in screen heights
    fn star_at(&self, s: &Star, t: f64) -> (f64, f64) {
        let a = s.b - RATE * t;
        (self.pole.0 + s.r * a.cos(), self.pole.1 + s.r * a.sin())
    }

    /// A trail a reaction can use: bright, mid-sky, its star above the mountains, not taken
    fn free_trail(&self, t: f64, dice: f64) -> Option<usize> {
        let pool: Vec<usize> = (0..NTRAILS)
            .filter(|&i| {
                let s = &self.stars[i];
                let (x, y) = self.star_at(s, t);
                s.r > 0.15 && s.r < 0.75 && x > self.aspect * 0.22 && x < self.aspect - 0.05 && y > 0.05 && y < 0.6
            })
            .filter(|i| !self.lanterns.iter().any(|l| l.1 == *i) && !self.lit.iter().any(|p| p.star == *i))
            .collect();
        (!pool.is_empty()).then(|| pool[(dice * pool.len() as f64) as usize % pool.len()])
    }

    fn react(&mut self, apps: &Apps, t: f64, now: f64) {
        let new: Vec<(Rgb, f64, f64)> = self.fresh.messages(apps).iter().map(|m| (rgb64(m.colour), m.t0, m.tau)).collect();
        for (colour, t0, tau) in new {
            if let Some(star) = self.free_trail(t, hash((t0.to_bits() % 100_003) as i32, 5, 0)) {
                self.lit.push(Lit { star, colour, t0, tau: (tau / 3.0).max(1.0) });
                if self.lit.len() > 4 {
                    self.lit.remove(0);
                }
            }
        }
        self.lit.retain(|p| now - p.t0 < p.tau * 6.0);
        // waiting apps keep their star; a new one takes a free trail
        self.lanterns.retain(|l| apps.waiting.iter().any(|w| w.source == l.0));
        for w in apps.waiting.iter().take(6) {
            if !self.lanterns.iter().any(|l| l.0 == w.source)
                && let Some(star) = self.free_trail(t, hash((w.born.to_bits() % 100_003) as i32, 6 + w.i as i32, 0))
            {
                self.lanterns.push((w.source.clone(), star));
            }
        }
        // a star that has turned off the screen (over the top, or past a side)
        // can't be rested on: its app moves to a free star in view
        for k in 0..self.lanterns.len() {
            let (x, y) = self.star_at(&self.stars[self.lanterns[k].1], t);
            if y > 0.02 && x > 0.0 && x < self.aspect {
                continue;
            }
            if let Some(star) = self.free_trail(t, hash(self.lanterns[k].1 as i32, 7, (t * 10.0) as i32)) {
                self.lanterns[k].1 = star;
            }
        }
    }
}

/// Which stroke follows a line going (tx, ty) in px: measured in cells, so `/` is a cell's diagonal
fn stroke_for(tx: f64, ty: f64, cw: f64, ch: f64) -> char {
    let mut ang = (ty / ch).atan2(tx / cw);
    if ang < 0.0 {
        ang += PI;
    }
    let o = ang / PI; // 0..1: 0 and 1 level, 0.5 upright; screen y points down
    if !(1.0 / 6.0..5.0 / 6.0).contains(&o) {
        '-'
    } else if o < 1.0 / 3.0 {
        '\\'
    } else if o < 2.0 / 3.0 {
        '|'
    } else {
        '/'
    }
}

impl Painter for StarTrails {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        self.frame(&mut Out::Gpu(gpu, target), look)
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        self.frame(&mut Out::Cpu(frame), look)
    }
}

impl StarTrails {
    /// Work out this frame and draw it to `out`. Returns the waiting app under the cursor.
    fn frame(&mut self, dest: &mut Out, look: &Look) -> Option<String> {
        let (t, now, apps) = (look.t, look.now, look.apps);
        self.react(apps, t, now);
        let flash = (1.0 - apps.flash_age(now) / 0.8).max(0.0);
        let d = self.sprites.dims;
        let (h, cw, ch, cols) = (d.h as f64, d.cw as f64, d.ch as f64, d.cols as usize);
        let (cx, cy) = (self.pole.0 * h, self.pole.1 * h);
        let mut out: Vec<Sprite> = Vec::new();
        // a character centred on (px, py), unless it is off the screen or behind the mountains
        let smooth = |out: &mut Vec<Sprite>, px: f64, py: f64, chr: char, col: [f32; 4]| {
            let c = (px / cw).floor();
            if c < 0.0 || c >= cols as f64 || py < -ch || py > self.sky[c as usize] * ch - ch * 0.35 {
                return;
            }
            out.push(self.sprites.centred(px as f32, py as f32, chr, col));
        };

        // ---- the trails: characters along each arc ----
        let lantern = |i: usize| self.lanterns.iter().find(|l| l.1 == i).and_then(|l| apps.waiting.iter().find(|w| w.source == l.0));
        for i in 0..NTRAILS {
            let s = &self.stars[i];
            // how it looks this frame: its colour and how much brighter than usual
            let (mut colour, mut boost) = (s.col, 1.0 + 0.8 * flash);
            if let Some(w) = lantern(i) {
                colour = rgb64(w.colour);
                boost *= 1.5 + 0.3 * (t * 1.6 + i as f64).sin();
            }
            if let Some(p) = self.lit.iter().find(|p| p.star == i) {
                let k = (-(now - p.t0) / p.tau).exp();
                colour = mixc(colour, p.colour, k);
                boost *= 1.0 + 1.6 * k;
            }
            let r = s.r * h;
            let (head, end) = (s.b - RATE * t, s.b - RATE * t + s.trail);
            // a character and a gap apart along the arc, measured in cells along its direction
            let step_at = |a: f64| GAP / (a.sin() / cw).hypot(a.cos() / ch) / r;
            let mut a = head + step_at(head) * 1.2 / GAP; // the star itself holds the first place
            let mut n = 0;
            while a < end {
                let (sa, ca) = (a.sin(), a.cos());
                let u = (a - head) / s.trail;
                // light along a trail: u = 0 at the star, 1 at the oldest light
                let cadence = 0.8 + 0.2 * (a * 9.0 + s.ph).sin().powi(2);
                let light = s.e * (0.12 + 0.9 * (1.0 - u).powf(0.7)) * cadence * boost;
                let (mut chr, mut alpha) = (stroke_for(-sa, ca, cw, ch), light);
                let mut show = true;
                if light < SPECK {
                    // the faded tail: a scattered few specks that turn with the star (keyed on n, not the screen)
                    show = hash(i as i32, n, 913) <= light / SPECK * 0.8;
                    chr = '.';
                    alpha = 0.35 + light;
                }
                if show {
                    smooth(&mut out, cx + r * ca, cy + r * sa, chr, f4(colour, (alpha * 1.15).min(1.0)));
                }
                a += step_at(a);
                n += 1;
            }
        }

        // ---- the stars themselves, at their true positions ----
        for (i, s) in self.stars.iter().enumerate() {
            let lan = if i < NTRAILS { lantern(i) } else { None };
            let tw = 0.91 + 0.08 * (t * 1.62 + s.ph).sin();
            let e = s.e * tw * (1.0 + 0.6 * flash) * if lan.is_some() { 1.3 } else { 1.0 };
            if e < 0.05 {
                continue;
            }
            let chr = if e > 0.74 { '*' } else if e > 0.46 { '+' } else if e > 0.22 { ':' } else { '.' };
            let (x, y) = self.star_at(s, t);
            let colour = lan.map_or(s.col, |w| mixc(rgb64(w.colour), [1.0, 1.0, 1.0], 0.25));
            smooth(&mut out, x * h, y * h, chr, f4(colour, (0.25 + e).min(1.0)));
        }
        // the pole star, steady, with a little cross of light
        let (pc, pr) = ((cx / cw).floor() as f32, (cy / ch).floor() as f32);
        for (dc, dr, chr, a) in [(0.0, 0.0, '*', 1.0), (1.0, 0.0, '.', 0.4), (-1.0, 0.0, '.', 0.4), (0.0, 1.0, ':', 0.3), (0.0, -1.0, ':', 0.3)] {
            out.push(self.sprites.on_grid(pc + dc, pr + dr, chr, f4(self.pole_col, a)));
        }

        // the mountains in front of it all
        let layers = [
            Layer::Chars(&out),
            Layer::KeptFlat(&self.rock, 0..self.far_rock),
            Layer::KeptChars(&self.rock_chars, 0..self.far_chars),
            Layer::KeptFlat(&self.rock, self.far_rock..self.all_rock),
            Layer::KeptChars(&self.rock_chars, self.far_chars..self.all_chars),
        ];
        // (a canvas colour is whole bytes)
        let bg = self.bg.map(|v| (v * 255.0).round() / 255.0);
        self.sprites.paint_to(dest, Some(bg), &layers);

        // the waiting app whose star the cursor is on
        let (x, y) = look.cursor?;
        let (x, y) = (x as f64 / h, y as f64 / h);
        self.lanterns
            .iter()
            .find(|l| {
                let (sx, sy) = self.star_at(&self.stars[l.1], t);
                (x - sx).hypot(y - sy) < 0.035
            })
            .map(|l| l.0.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::Reaction;

    /// A waiting app's star is always in view, so the cursor can rest on it:
    /// over a whole turn of the sky, when its star goes over the top it moves (WS7-4)
    #[test]
    fn a_waiting_apps_star_stays_in_view() {
        let to = Target { format: wgpu::TextureFormat::Bgra8Unorm, px_w: 320, px_h: 180, dpr: 1.0 };
        let mut s = startrails_on(None, to, &Opts::new());
        let mut apps = Apps::default();
        apps.on(Reaction::Lanterns(vec![("gmail".into(), [255, 0, 0]), ("slack".into(), [0, 255, 0])]), 0.0);
        let (mut moved, mut last) = (0, Vec::new());
        // a turn of the sky is 2 pi / RATE (about five minutes), at 1 s steps
        for k in 0..(TAU / RATE) as i32 + 60 {
            let now = k as f64;
            s.react(&apps, now + 40.0, now);
            assert_eq!(s.lanterns.len(), 2);
            for l in &s.lanterns {
                let (x, y) = s.star_at(&s.stars[l.1], now + 40.0);
                assert!(y > 0.0 && x > 0.0 && x < s.aspect, "{}'s star at ({x:.2}, {y:.2}), out of view at {now} s", l.0);
            }
            let stars: Vec<usize> = s.lanterns.iter().map(|l| l.1).collect();
            if !last.is_empty() && stars != last {
                moved += 1;
            }
            last = stars;
        }
        assert!(moved > 0, "no star ever turned off the screen: the test sees nothing");
    }
}
