//! Strands (src/wallpapers/strands.js): thin pointed strokes of dense
//! characters that follow a field, the look of currents and magnet. A scene
//! says where each strand starts, how long and bright it is and which way the
//! field runs; this traces it, keeps strands apart (one that would run into
//! another fades out whole) and lays them out as characters.
//!
//!   begin(dt)            each frame, then for every strand
//!   if !sitting_out(id) { add(id, x, y, length, light, colour, white, dir) }
//!                        dir(x, y) gives the field there; None ends the strand
//!   end(gpu, target, t)
//!
//! Lengths in screen heights; the order strands are added decides who gets the room.

use super::Target;
use super::impossible::FINE;
use super::night::{Flags, Grid};
use crate::gpu::Gpu;
use crate::noise::{hash, sstep};

/// thin strokes by direction, then by light
pub const GLYPHS: &str = "|/\\'-._.:-=+*#%@";

struct Strand {
    base: [f64; 3],
    light: f64,
    len: f64,
    /// its pieces are `first ..= first + m`
    m: usize,
    white: f64,
    first: usize,
}

pub struct Strands {
    pub grid: Grid,
    cols: usize,
    rows: usize,
    /// a cell's size in screen heights
    cw_h: f64,
    ch_h: f64,
    /// the screen's width in heights
    pub aspect: f64,
    pub h: f32,
    // Room between strands: taken in a fixed order, each marks where it runs
    // on a coarse grid; one that runs into strands before it fades out whole
    taken: Vec<u8>,
    tw: usize,
    th: usize,
    tg: f64,
    /// per strand id, 0..1, eased over about a second
    fade: Vec<f32>,
    fresh: bool,
    frame_no: usize,
    ease: f64,
    ease_hidden: f64,
    /// this frame's pieces: x, y and the direction
    pieces: Vec<[f32; 4]>,
    strands: Vec<Strand>,
    most: usize,
    // per cell: the brightest light so far (strands don't add up), whose
    // strand, its direction's character (7 = beside the line), its colour
    best: Vec<f32>,
    own: Vec<u32>,
    slot: Vec<u8>,
    rgb: Vec<f32>,
    dither: Vec<f64>,
    used: Vec<usize>,
    ramp_at: [f64; 9],
}

/// The character for a thin line through a cell along (dx, dy), fy down the cell
fn glyph(dx: f64, dy: f64, fy: f64) -> u8 {
    if dy.abs() > 0.9 * dx.abs() {
        return if dy.abs() > 2.9 * dx.abs() {
            0
        } else if dx * dy > 0.0 {
            2
        } else {
            1
        };
    }
    if fy < 0.3 {
        3
    } else if fy < 0.68 {
        4
    } else if fy < 0.86 {
        5
    } else {
        6
    }
}

impl Strands {
    /// `count`: strand ids run below it; at most `most` are drawn at once
    pub fn new(gpu: &Gpu, to: Target, name: &str, count: usize, most: usize) -> Strands {
        let grid = Grid::new(Some(gpu), to, name, FINE, GLYPHS, Flags::default());
        let d = grid.dims();
        let (cols, rows) = (grid.cols, grid.rows);
        let (cw_h, ch_h, aspect) = ((d.cw / d.h) as f64, (d.ch / d.h) as f64, (d.w / d.h) as f64);
        let tg = ch_h * 1.3;
        let (tw, th) = ((aspect / tg).ceil() as usize + 2, (1.0 / tg).ceil() as usize + 2);
        let dither = (0..cols * rows).map(|i| (hash((i % cols) as i32, (i / cols) as i32, 7) - 0.5) / 63.0).collect();
        let mut ramp_at = [0.0; 9];
        for (k, v) in ramp_at.iter_mut().enumerate() {
            *v = (k as f64 / 9.0).powf(1.0 / 0.55) / 1.1;
        }
        Strands {
            grid,
            cols,
            rows,
            cw_h,
            ch_h,
            aspect,
            h: d.h,
            taken: vec![0; tw * th],
            tw,
            th,
            tg,
            fade: vec![0.0; count],
            fresh: true,
            frame_no: 0,
            ease: 1.0,
            ease_hidden: 1.0,
            pieces: Vec::new(),
            strands: Vec::new(),
            most,
            best: vec![0.0; cols * rows],
            own: vec![0; cols * rows],
            slot: vec![0; cols * rows],
            rgb: vec![0.0; cols * rows * 3],
            dither,
            used: Vec::new(),
            ramp_at,
        }
    }

    pub fn begin(&mut self, dt: f64) {
        self.taken.fill(0);
        self.frame_no += 1;
        self.pieces.clear();
        self.strands.clear();
        self.ease = 1.0 - (-dt / 0.8).exp();
        self.ease_hidden = 1.0 - (-6.0 * dt / 0.8).exp();
    }

    /// One that has faded out looks for room again every sixth frame (0.3 s)
    pub fn sitting_out(&self, id: usize) -> bool {
        !self.fresh && self.fade[id] < 0.02 && (id + self.frame_no) % 6 != 0
    }

    /// Walk along the flow from root to tip like a brush stroke: thin and dark
    /// at the root, wide and bright at the tip.
    #[allow(clippy::too_many_arguments)]
    pub fn add(&mut self, id: usize, mut x: f64, mut y: f64, mut len: f64, mut light: f64, base: [f64; 3], white: f64, mut dir: impl FnMut(f64, f64) -> Option<(f64, f64)>) {
        let step = self.ch_h * 1.1;
        let steps = ((len / step).ceil() as usize).max(2);
        let mut m = steps.min(299);
        let first = self.pieces.len();
        let (mut hits, mut seen) = (0, 0);
        let mut s = 0;
        while s <= m {
            let Some((vx, vy)) = dir(x, y) else {
                // it ends here
                if s == 0 {
                    self.pieces.truncate(first);
                    return;
                }
                m = s - 1;
                len = step.max(m as f64 * step);
                break;
            };
            let v = vx.hypot(vy);
            let v = if v == 0.0 { 1.0 } else { v };
            let (dx, dy) = (vx / v, vy / v);
            self.pieces.push([x as f32, y as f32, dx as f32, dy as f32]);
            if s as f64 > m as f64 * 0.25 {
                // (the dark root doesn't matter)
                seen += 1;
                if x >= 0.0 && x < self.aspect && y >= 0.0 && y < 1.0 {
                    let i = ((y / self.tg).floor() as usize + 1) * self.tw + (x / self.tg).floor() as usize + 1;
                    if self.taken[i] != 0 {
                        hits += 1;
                    }
                }
            }
            x += dx * step;
            y += dy * step;
            s += 1;
        }
        self.pieces.truncate(first + m + 1);
        if m < 2 {
            self.pieces.truncate(first);
            return;
        }
        let want = 1.0 - sstep(0.12, 0.4, hits as f64 / seen.max(1) as f64);
        let was = self.fade[id] as f64;
        self.fade[id] = if self.fresh { want } else { was + (want - was) * if was < 0.02 { self.ease_hidden } else { self.ease } } as f32;
        if want > 0.5 {
            for s in (m as f64 * 0.25).ceil() as usize..=m {
                let p = self.pieces[first + s];
                let (tx, ty) = ((p[0] as f64 / self.tg).floor() as i64 + 1, (p[1] as f64 / self.tg).floor() as i64 + 1);
                if tx < 1 || ty < 1 || tx >= self.tw as i64 - 1 || ty >= self.th as i64 - 1 {
                    continue;
                }
                let i = ty as usize * self.tw + tx as usize;
                for j in [i, i - 1, i + 1, i - self.tw, i + self.tw] {
                    self.taken[j] = 1;
                }
            }
        }
        light *= self.fade[id] as f64;
        if light < 0.05 || self.strands.len() >= self.most {
            self.pieces.truncate(first);
            return;
        }
        self.strands.push(Strand { base, light, len, m, white, first });
    }

    /// Each short straight piece of a strand lights the cells near its line. A
    /// cell keeps the brightest light that reaches it.
    fn draw_strand(&mut self, n: usize) {
        let Strand { base, light, len, m, white, first } = self.strands[n];
        let (cw_h, ch_h) = (self.cw_h, self.ch_h);
        let step = ch_h * 1.1;
        let reach = step * 0.62;
        for s in 0..=m {
            let p = self.pieces[first + s];
            let (x, y, dx, dy) = (p[0] as f64, p[1] as f64, p[2] as f64, p[3] as f64);
            // what changes along a strand: how far the light has risen, its slope, the width, the head's white
            let fr = s as f64 / m as f64;
            let l0 = light * (0.1 + 0.95 * fr.powf(1.3));
            let slope = light * 0.95 * 1.3 * fr.max(0.02).powf(0.3) / len;
            // thin, and pointed at both ends
            let w = ch_h * (0.34 + 0.26 * sstep(0.0, 0.65, fr) * (1.0 - sstep(0.75, 1.0, fr)));
            let hot = 0.2 * sstep(0.7, 1.0, fr) * white; // tips run towards white
            let iw = 1.0 / (w * w);
            let (hx, hy) = (dx.abs() * step * 0.5 + w * 1.6, dy.abs() * step * 0.5 + w * 1.6);
            let c0 = (((x - hx) / cw_h).floor() as i64).max(0);
            let c1 = (((x + hx) / cw_h).floor() as i64).min(self.cols as i64 - 1);
            let r0 = (((y - hy) / ch_h).floor() as i64).max(0);
            let r1 = (((y + hy) / ch_h).floor() as i64).min(self.rows as i64 - 1);
            let g = glyph(dx, dy, y / ch_h - (y / ch_h).floor());
            for r in r0..=r1 {
                let ey = (r as f64 + 0.5) * ch_h - y;
                for c in c0..=c1 {
                    let i = r as usize * self.cols + c as usize;
                    let ex = (c as f64 + 0.5) * cw_h - x;
                    let al = ex * dx + ey * dy;
                    if al > reach || al < -reach {
                        continue;
                    }
                    let pe = ex * dy - ey * dx;
                    let e2 = pe * pe * iw;
                    if e2 > 2.6 {
                        continue;
                    }
                    let best = self.best[i] as f64;
                    let v = (l0 + slope * al) * (-e2).exp();
                    if v < 0.045 || v <= best {
                        continue;
                    }
                    if best == 0.0 {
                        self.used.push(i);
                    }
                    self.best[i] = v as f32;
                    self.own[i] = n as u32;
                    self.slot[i] = if e2 < 0.8 { g } else { 7 };
                    let h = hot * v;
                    for q in 0..3 {
                        self.rgb[i * 3 + q] = (base[q] + (1.0 - base[q]) * h) as f32;
                    }
                }
            }
        }
    }

    /// Where a brighter strand touches, the dimmer one gives way: its edge goes
    /// dark, its middle sinks back, so strands never run into each other. Then
    /// light becomes characters.
    fn ink(&mut self) {
        let (cols, n) = (self.cols as i64, self.best.len() as i64);
        let around = [-cols - 1, -cols, -cols + 1, -1, 1, cols - 1, cols, cols + 1];
        for u in 0..self.used.len() {
            let i = self.used[u];
            let (own, slot) = (self.own[i], self.slot[i]);
            let mut v = self.best[i] as f64;
            let touched = around.iter().any(|d| {
                let j = i as i64 + d;
                j >= 0 && j < n && self.best[j as usize] as f64 > v && self.own[j as usize] != own
            });
            if touched {
                if slot == 7 {
                    continue;
                }
                v *= 0.35;
            }
            // dense characters early on: the colour carries the fade, so a strand reads as one solid stroke
            let mut g = slot as usize;
            if v >= 0.13 || slot == 7 {
                g = 7;
                while g < 15 && v >= self.ramp_at[g - 6] {
                    g += 1;
                }
            }
            let lift = 1.8 * v.powf(0.7); // characters cover little of their cell
            let mut c = [self.rgb[i * 3] as f64 * lift, self.rgb[i * 3 + 1] as f64 * lift, self.rgb[i * 3 + 2] as f64 * lift];
            // Brighter than full: all three channels come down together, easing
            // in, and the rest goes towards white (cut off one by one they shifted the hue)
            let top = c[0].max(c[1]).max(c[2]);
            if top >= 0.75 {
                let held = 1.0 - 0.25 * ((0.75 - top) / 0.25).exp();
                let k = held / top;
                let white = 0.6 * (1.0 - ((held - top) / 0.8).exp());
                for q in &mut c {
                    *q = *q * k + (1.0 - *q * k) * white;
                }
            }
            // colours go in steps of 4: dithered, so fades don't band
            let d = self.dither[i];
            self.grid.put_slot(i, g as u8 + 1, c[0] + d, c[1] + d, c[2] + d);
        }
    }

    pub fn end(&mut self, gpu: &Gpu, target: &wgpu::TextureView, t: f32) {
        self.fresh = false;
        self.grid.clear();
        // only the cells drawn last time need clearing
        for &i in &self.used {
            self.best[i] = 0.0;
        }
        self.used.clear();
        for n in 0..self.strands.len() {
            self.draw_strand(n);
        }
        self.ink();
        self.grid.draw(gpu, target, t);
    }
}
