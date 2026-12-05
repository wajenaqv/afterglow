//! Radar (src/wallpapers/radar.js): a phosphor radar screen. A beam sweeps
//! round; everything it passes flares and decays slowly. Waiting apps are
//! labelled contacts the beam refreshes each pass; a message is a new contact
//! coming in from the rim. The decay needs no memory: a cell's light comes
//! from how long ago the beam passed it.

use super::night::{Flags, Grid};
use super::techy::{self, Phosphor, Rgb, mixc, rgb64, scale, slope_char};
use super::{Device, Look, Opts, Out, Painter, Target};
use crate::cpu::Frame;
use crate::apps::Fresh;
use crate::gpu::{FontSize, Gpu};
use crate::noise::{hash, sstep, vnoise};
use std::f64::consts::{PI, TAU};

const SWEEP: f64 = 6.0; // seconds per turn of the beam
const W_BEAM: f64 = TAU / SWEEP;
const TAU_PH: f64 = 2.4; // phosphor decay, seconds
pub const DEFAULT_FONT: FontSize = FontSize { rows: 105.0, min: 6.0, max: 12.0, line: 1.02 };

/// A new message's contact
struct Contact {
    colour: Rgb,
    t0: f64,
    /// its bearing
    a: f64,
    tau: f64,
}

struct Radar {
    grid: Grid,
    ph: Phosphor,
    contacts: Vec<Contact>,
    fresh: Fresh,
}

pub fn radar(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    radar_on(Some(gpu), to, opts)
}
/// The same drawn on the CPU
pub fn radar_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(radar_on(None, to, opts))
}

fn radar_on(gpu: Device, to: Target, opts: &Opts) -> Box<dyn Painter> {
    let glyphs = r".:-=+*#%@|/\_o<>[]()',ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let grid = Grid::new(gpu, to, "radar", DEFAULT_FONT, glyphs, Flags { crt: techy::crt(opts), ..Default::default() });
    Box::new(Radar { grid, ph: techy::phosphor(opts), contacts: Vec::new(), fresh: Fresh::default() })
}

/// Seconds since the beam last passed bearing a
fn age_at(a: f64, t: f64) -> f64 {
    (W_BEAM * t - a).rem_euclid(TAU) / W_BEAM
}

impl Painter for Radar {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        self.frame(&mut Out::Gpu(gpu, target), look)
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        self.frame(&mut Out::Cpu(frame), look)
    }
}

impl Radar {
    /// Work out this frame and draw it to `out`. Returns the waiting app under the cursor.
    fn frame(&mut self, out: &mut Out, look: &Look) -> Option<String> {
        let (t, d) = (look.t, self.grid.dims());
        let (cols, rows) = (self.grid.cols as i32, self.grid.rows as i32);
        let (cw_h, ch_h, aspect) = ((d.cw / d.h) as f64, (d.ch / d.h) as f64, (d.w / d.h) as f64);
        // the scope centred
        let (radius, cx, cy) = ((aspect * 0.42).min(0.44), aspect / 2.0, 0.5);
        let ph = &self.ph;
        // the phosphor's colour for light swept `age` seconds ago: a blue-white flash cooling into its colour
        let phosphor = |base: Rgb, age: f64, k: f64| scale(mixc(ph.flash, base, sstep(0.0, 0.7, age)), k);

        // a message comes in at the edge just ahead of the beam, so it shows at once
        for m in self.fresh.messages(look.apps) {
            self.contacts.push(Contact { colour: rgb64(m.colour), t0: t, a: (W_BEAM * t + 0.5) % TAU, tau: (m.tau / 2.0).max(2.0) });
            if self.contacts.len() > 6 {
                self.contacts.remove(0);
            }
        }
        self.contacts.retain(|c| t - c.t0 < c.tau * 5.0);
        let flash = (1.0 - look.apps.flash_age(look.now)).max(0.0);
        let grid = &mut self.grid;
        grid.clear();

        // ---- the scope, cell by cell ----
        let c0 = (((cx - radius * 1.02) / cw_h).floor() as i32).max(0);
        let c1 = (((cx + radius * 1.02) / cw_h).ceil() as i32).min(cols - 1);
        let r0 = (((cy - radius * 1.02) / ch_h).floor() as i32).max(0);
        let r1 = (((cy + radius * 1.02) / ch_h).ceil() as i32).min(rows - 1);
        for r in r0..=r1 {
            let dy = (r as f64 + 0.5) * ch_h - cy;
            for c in c0..=c1 {
                let dx = (c as f64 + 0.5) * cw_h - cx;
                let dist = dx.hypot(dy);
                if dist > radius {
                    continue;
                }
                let a = dy.atan2(dx).rem_euclid(TAU);
                let age = age_at(a, t);
                let lit = (-age / TAU_PH).exp() + 0.35 * flash;
                let rev = ((W_BEAM * t - a) / TAU).floor() as i32; // which pass this is, for the clutter
                let (mut g, mut k) = (None, 0.0);
                if age < 0.05 && dist > 0.01 {
                    // the beam itself: a bright line with a soft trailing edge
                    g = Some(slope_char(a));
                    k = 1.25;
                } else if age < 1.6 && hash(c, r, rev) < 0.45 * (-age / 0.35).exp() {
                    // the wedge of afterglow trailing the beam, thinning out as it fades
                    g = Some(if age < 0.2 { ':' } else { '.' });
                    k = 0.75 * (-age / 0.5).exp();
                }
                // range rings, bearing ticks and the cross: always faintly there, bright when swept
                let ring_w = 0.55 * ch_h;
                let (mut feat, mut fg) = (0.0, None);
                for q in 1..=4 {
                    if (dist - radius * q as f64 / 4.0).abs() < ring_w * if q == 4 { 1.0 } else { 0.8 } {
                        feat = if q == 4 { 0.9 } else { 0.55 };
                        fg = Some(slope_char(a + PI / 2.0));
                    }
                }
                let deg = a.to_degrees();
                let tick5 = (((deg + 2.5) % 10.0) - 2.5).abs() < 0.9;
                let tick30 = (((deg + 15.0) % 30.0) - 15.0).abs() < 0.9;
                if dist > radius * if tick30 { 0.9 } else { 0.955 } && tick5 {
                    feat = 0.8;
                    fg = Some(slope_char(a));
                }
                if fg.is_none() && (dx.abs() < 0.5 * cw_h || dy.abs() < 0.5 * ch_h) {
                    feat = 0.3;
                    fg = Some(if dx.abs() < 0.5 * cw_h { '|' } else { '-' });
                }
                // ground returns: a coastline (a contour of the noise) with sparse returns inland, and clutter near the centre
                let (mut ret, mut rg) = (0.0, None);
                let lv = 0.7 * vnoise(dx * 6.0 + 11.0, dy * 6.0 + 3.0, 21) + 0.3 * vnoise(dx * 22.0, dy * 22.0, 22);
                let sector = sstep(0.45 * radius, 0.62 * radius, dist) * sstep(0.05, 0.3, dx * 0.6 - dy);
                if sector > 0.05 && (lv - 0.6).abs() < 0.018 {
                    ret = 0.6 * sector;
                    rg = Some(slope_char(a + 1.2));
                } else if sector > 0.05 && lv > 0.6 && hash(c, r, 23) < 0.12 {
                    ret = 0.3 * sector;
                    rg = Some(if hash(c, r, 24) < 0.5 { '.' } else { ':' });
                } else if dist < 0.32 * radius && hash(c, r, 97 + rev) < 0.09 * (1.0 - dist / (0.32 * radius)) {
                    ret = 0.6;
                    rg = Some(if hash(c, r, 5) < 0.5 { '.' } else { ':' });
                }
                if g.is_none() && ret > 0.0 && lit * ret > 0.06 {
                    g = rg;
                    k = (0.25 + lit) * ret;
                } else if g.is_none() && fg.is_some() {
                    g = fg;
                    k = feat * (0.14 + 0.85 * lit);
                }
                if let Some(g) = g {
                    if k > 0.04 {
                        grid.put_at(c, r, g, phosphor(ph.ink, age, k));
                    }
                }
            }
        }

        // ---- bearings round the rim, and a few readouts ----
        for b in (0..360).step_by(30) {
            let a = (b as f64 - 90.0).to_radians(); // 000 at the top
            let (x, y) = (cx + radius * 1.07 * a.cos(), cy + radius * 1.07 * a.sin());
            grid.text((x / cw_h).round() as i32 - 1, (y / ch_h).round() as i32, &format!("{b:03}"), scale(ph.dim, 0.8));
        }
        let (hc, hr) = (((cx + radius * 0.75) / cw_h).round() as i32, ((cy + radius * 0.92) / ch_h).round() as i32);
        let dim = scale(ph.dim, 0.9);
        let waiting = &look.apps.waiting;
        grid.text(hc, hr, "RNG 40NM", dim);
        grid.text(hc, hr + 1, &format!("SWP {SWEEP:.1}S"), dim);
        grid.text(hc, hr + 2, &format!("TGT {:02}", waiting.len() + self.contacts.len()), dim);

        // ---- contacts: waiting apps, each on a slow drift along a fixed course ----
        let lantern_at = |i: usize, t: f64| {
            let r = radius * (0.3 + 0.55 * ((i as f64 * 0.618 + 0.21) % 1.0));
            let a = TAU * ((i as f64 * 0.381 + 0.13) % 1.0) + 0.006 * t * if i % 2 == 1 { 1.0 } else { -1.0 };
            (cx + r * a.cos(), cy + r * a.sin(), a)
        };
        for (i, l) in waiting.iter().enumerate().take(8) {
            let colour = rgb64(l.colour);
            let (x, y, a) = lantern_at(i, t);
            let age = age_at(a, t);
            // echoes of where it was on the last passes, fading
            for k in (1..=3).rev() {
                let (px, py, _) = lantern_at(i, t - k as f64 * SWEEP);
                grid.put_at((px / cw_h).floor() as i32, (py / ch_h).floor() as i32, '.', scale(colour, 0.5 * (-(k as f64) * 0.7).exp()));
            }
            let k = 0.4 + 1.2 * (-age / 3.0).exp() + 0.4 * flash; // refreshed each pass, never quite gone
            let (cc, cr) = ((x / cw_h).floor() as i32, (y / ch_h).floor() as i32);
            grid.put_at(cc, cr, '@', phosphor(colour, age, k));
            grid.put_at(cc - 1, cr, '<', phosphor(colour, age, k * 0.5));
            grid.put_at(cc + 1, cr, '>', phosphor(colour, age, k * 0.5));
            let name: String = l.source.to_uppercase().chars().filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit()).take(10).collect();
            grid.text(cc + 3, cr, &name, scale(colour, 0.35 + 0.4 * (-age / 3.0).exp()));
        }
        // ---- contacts: new messages, coming in from the edge ----
        for p in &self.contacts {
            let s = t - p.t0;
            let dist = radius * (0.97 - 0.035 * s);
            if dist < 0.1 * radius {
                continue;
            }
            let (x, y) = (cx + dist * p.a.cos(), cy + dist * p.a.sin());
            let age = age_at(p.a, t);
            grid.put_at((x / cw_h).floor() as i32, (y / ch_h).floor() as i32, '*', phosphor(p.colour, age, (0.5 + 1.3 * (-age / 2.5).exp()) * (-s / p.tau).exp()));
        }

        grid.draw_to(out, t as f32);
        // the waiting app the cursor is on
        let places: Vec<(usize, &str)> = waiting.iter().enumerate().take(8).map(|(i, l)| (i, l.source.as_str())).collect();
        techy::over(look.cursor, d.h, &places, |p| {
            let (x, y, _) = lantern_at(p.0, t);
            (x, y)
        }, 0.04)
        .map(|p| p.1.to_string())
    }
}
