//! The animated clock styles of the clock wallpaper, after real CRT displays
//! (src/wallpapers/crtclock.js), on the night-scene renderer:
//!
//!   radar  the sweep is the second hand. Rings, and blips for the hours (the
//!          12 marks), the hour (near the middle) and the minute (further
//!          out). A blip flashes blue-white when the sweep passes over it and
//!          cools to amber. A new message is a new contact in the app's colour.
//!   scope  an oscilloscope clock: a beam draws the face, the 12 marks and the
//!          three hands, over and over; the trace fades behind it. A new
//!          message tints the trace in the app's colour for its afterglow.
//!
//! The time and the date are a line of text under the face, the waiting apps'
//! dots under that.

use super::clock::{DateLine, Dots, col};
use super::clocktime::{self, Moment};
use super::night::{self, Flags};
use super::{Look, Opts, Painter, Target};
use crate::apps::Fresh;
use crate::gpu::{FontSize, Gpu, Layers};
use crate::noise::hash;
use std::f64::consts::{PI, TAU};

const SCOPE_PERIOD: f64 = 1.6; // seconds for the beam to draw everything once

struct CrtClock {
    layers: Layers,
    date: DateLine,
    scope: bool,
    tint: [f64; 3],
    twelve: bool,
    still: bool,
    /// the face's centre and radius, screen heights
    cx: f64,
    cy: f64,
    r: f64,
    fresh: Fresh,
    /// a message: its colour, when (the scene's clock), how long it takes to fade
    pulse: ([f64; 3], f64, f64),
    contact: [f64; 2],
    dots: Dots,
}

pub fn crt_clock(gpu: &Gpu, to: Target, opts: &Opts, style: &str) -> Box<dyn Painter> {
    let scope = style == "scope";
    // natural: the green of real phosphor; the other palettes their main colour
    let tint = if opts.get("tint").is_none_or(|t| t == "natural") { [0.2, 1.0, 0.55] } else { clocktime::palette(opts)[1].map(|v| v / 255.0) };
    let size = opts.get("size").and_then(|s| s.parse::<f64>().ok()).unwrap_or(1.0).clamp(0.5, 1.6);
    let (w, h) = (to.px_w as f64 / to.dpr as f64, to.px_h as f64 / to.dpr as f64);
    let aspect = w / h;
    let r = (aspect * 0.4).min(0.32) * size;
    let layers = night::lit(gpu, to, "crtclock", FontSize { rows: 130.0, min: 5.0, max: 11.0, line: 1.02 }, night::RAMP, Flags::default(), include_str!("crtclock.wgsl"), vec![], &[]);
    let em = (r * h * 0.075).clamp(13.0, 22.0) as f32;
    Box::new(CrtClock {
        layers,
        date: DateLine::new(gpu, to, em),
        scope,
        tint,
        twelve: clocktime::twelve(opts),
        still: opts.contains_key("still"),
        cx: aspect / 2.0,
        cy: 0.44,
        r,
        fresh: Fresh::default(),
        pulse: ([0.0; 3], -1e9, 4.0),
        contact: [-9.0, -9.0],
        dots: Dots::default(),
    })
}

impl Painter for CrtClock {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        let (t, now, apps) = (look.t, look.now, look.apps);
        // (a still shows the time it is made at, as the web's does)
        let m = Moment::now();
        let sec = m.second as f64 + m.ms as f64 / 1000.0;
        let min = m.minute as f64 + sec / 60.0;
        let hour = (m.hour % 12) as f64 + min / 60.0;
        let angle = |share: f64| share * TAU - PI / 2.0;
        let (sec_a, min_a, hour_a) = (angle(sec / 60.0), angle(min / 60.0), angle(hour / 12.0));
        // the scope's path: the circle, 12 marks, 3 hands
        let path = TAU * self.r + 12.0 * 0.11 * self.r + (0.5 + 0.8 + 0.92) * self.r;
        let beam = (t % SCOPE_PERIOD) / SCOPE_PERIOD * path;

        if let Some(msg) = self.fresh.messages(apps).last() {
            // on the radar the contact stays three times as long
            self.pulse = (msg.colour.map(|v| v as f64), t, (msg.tau as f64 * if self.scope { 1.0 } else { 3.0 }).max(1.0));
            // radar: the contact appears somewhere between the rings
            let seed = (msg.t0.to_bits() % 100_003) as i32;
            let (a, rr) = (hash(seed, 1, 0) * TAU, self.r * (0.3 + hash(seed, 2, 0) * 0.55));
            self.contact = [self.cx + a.cos() * rr, self.cy + a.sin() * rr];
        }
        let k = (1.0 - (t - self.pulse.1) / self.pulse.2).max(0.0);
        let flash = (1.0 - apps.flash_age(now) / 0.4).max(0.0) * 0.8;
        let f = |v: f64| v as f32;
        let x = [
            [f(self.cx), f(self.cy), f(self.r), if self.scope { 1.0 } else { 0.0 }],
            [f(sec_a), f(hour_a), f(min_a), f(sec_a)],
            [f(beam), f(path), f(flash), 0.0],
            [f(self.tint[0]), f(self.tint[1]), f(self.tint[2]), 0.0],
            [f(self.pulse.0[0] * k), f(self.pulse.0[1] * k), f(self.pulse.0[2] * k), 0.0],
            [f(self.contact[0]), f(self.contact[1]), 0.0, 0.0],
            [3.0 / 255.0, 3.0 / 255.0, 8.0 / 255.0, 0.0],
        ];
        self.layers.draw(gpu, target, t as f32, 0.0, 0.0, &x);
        if self.still {
            return None;
        }
        // the time and date under the face, then the waiting apps' dots
        let d = self.layers.dims;
        let (h, em) = (d.h as f64, self.date.em as f64);
        let top = (self.cy + self.r) * h + 28.0;
        let text = format!("{} · {}", m.time_text(self.twelve), m.date_text(self.twelve));
        let (dots, over) = self.dots.lay(apps, now, d.w as f64 / 2.0, top + (1.2 + 1.3 + 0.6) * em, em, look.cursor);
        self.date.paint(gpu, target, &text, top as f32, col(self.tint.map(|v| (v * 170.0).round()), 1.0), &dots);
        over
    }
}
