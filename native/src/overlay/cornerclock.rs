//! The clock in a corner of each monitor (the web version's hoverclock.js):
//! rest the cursor in its corner for half a second and the time fades in, with
//! the day and date underneath; it fades out a second after the cursor leaves.
//! Or it is always there. Every style of clockstyles.rs, in the showing
//! wallpaper's colours, the brand's, or one of your own.

use super::draw::{Canvas, Rgb, Style, mix};
use super::quads::Item;
use super::{Placed, Shared, Tools, View, ease, epoch_ms};
use crate::scenes::clockstyles::{self, clock_grid};
use crate::scenes::clocktime::{BRAND, Moment, parse_hex, twelve_for};

const ZONE_W: f32 = 220.0; // the corner you rest in, CSS px
const ZONE_H: f32 = 140.0;
const EDGE_X: f32 = 36.0; // where the clock sits, from the side
const EDGE_TOP: f32 = 30.0;
const EDGE_BOTTOM: f32 = 72.0; // clear of a taskbar
const SHOW_AFTER: f64 = 0.5;
const HIDE_AFTER: f64 = 1.0;

/// A style's font size at medium, CSS px (clockstyles.js `px`)
fn size_of(style: &str) -> f32 {
    match style {
        "text" => 52.0,
        "words" => 24.0,
        "lcd" => 15.0,
        "slant" | "binary" => 14.0,
        "bars" => 13.0,
        "big" | "doom" | "split-flap" => 12.0,
        "constellation" | "circuit" => 11.0,
        "isometric" | "hatch" | "dial" => 10.0,
        "heywajih" => 6.0,
        _ => 9.0, // lean, flip-dot, extruded, rain
    }
}

fn zoom(size: &str) -> f32 {
    match size {
        "small" => 0.75,
        "large" => 1.4,
        "huge" => 2.0,
        _ => 1.0,
    }
}

/// One row's colour (y of n rows); dim cells are faint (clockcolours.js rowColour)
pub fn row_colour(colours: &[Rgb; 2], y: usize, n: usize, dim: bool, solid: bool) -> Rgb {
    let c = mix(colours[0], colours[1], if solid { 0.85 } else if n > 1 { y as f32 / (n - 1) as f32 } else { 0.55 }).map(f32::round);
    if dim { c.map(|v| (v * 0.4).round()) } else { c }
}

#[derive(Default)]
pub struct CornerClock {
    hovered: bool,
    in_since: Option<f64>,
    out_since: Option<f64>,
    a: f32,
    pic: Option<Placed>,
    at: (f32, f32),
    text: String,
    drawn: f64,
    stale: bool,
}

impl CornerClock {
    /// Its settings changed: hidden, and shown again by them
    pub fn reset(&mut self) {
        *self = CornerClock::default();
    }
    /// Its colours changed
    pub fn repaint(&mut self) {
        self.stale = true;
    }

    pub fn frame(&mut self, t: &mut Tools, s: &Shared, view: View, cursor: Option<(f32, f32)>, paused: bool, now: f64, dt: f32, wall: [Rgb; 2]) -> bool {
        let c = &s.clock;
        // never while the clock wallpaper shows (one clock is enough), nor with corners switched off
        let allowed = c.on && s.wall != "clock" && s.hover.on;
        let (right, bottom) = (c.corner.ends_with("right"), c.corner.starts_with("bottom"));
        if allowed && !c.always {
            let inside = cursor.is_some_and(|(x, y)| {
                let in_x = if right { x >= view.w - ZONE_W && x < view.w } else { x >= 0.0 && x < ZONE_W };
                let in_y = if bottom { y >= view.h - ZONE_H && y < view.h } else { y >= 0.0 && y < ZONE_H };
                in_x && in_y
            });
            if inside {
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
        } else {
            (self.hovered, self.in_since, self.out_since) = (false, None, None);
        }
        let want = allowed && (c.always || self.hovered);
        let mut changed = ease(&mut self.a, if want { 1.0 } else { 0.0 }, dt, 0.6);
        if !want {
            if self.a == 0.0 {
                self.pic = None; // costs nothing while hidden
            }
            return changed;
        }

        // drawn again when the minute turns; moving styles also in between, unless the wallpaper is paused
        let m = Moment::now();
        let twelve = twelve_for(&c.hours);
        let text = m.time_text(twelve);
        let every = clockstyles::every(&c.style);
        if self.pic.is_some() && !self.stale && text == self.text && !(every > 0.0 && !paused && now - self.drawn >= every) {
            return changed;
        }
        changed = true;
        (self.text, self.drawn, self.stale) = (text, now, false);

        let colours: [Rgb; 2] = match parse_hex(Some(&c.colour)) {
            Some(own) => [own.map(|v| v as f32); 2],
            None if c.colour == "brand" => BRAND.map(|c| c.map(|v| v as f32)),
            None => wall,
        };
        let (d, z) = (view.d, zoom(&c.size));
        let (px, bold) = (size_of(&c.style) * z * d, clockstyles::bold(&c.style));
        let grid = clock_grid(&c.style, &self.text, epoch_ms(), &m, twelve);
        let (n, cols) = (grid.len(), grid.iter().map(Vec::len).max().unwrap_or(0));
        let (cw, line) = (t.ty.cell(px, bold), px * 1.05);
        let solid = c.fill == "solid";
        // one line of text has no rows to fade over: the fade is inside the letters
        let inside = n == 1 && !solid && colours[0] != colours[1];
        let sigma = if inside { 3.0 } else { 4.0 } * z * d;
        let date = m.date_text(twelve);
        let (date_px, gap) = (13.0 * z * d, 10.0 * z * d);
        let (grid_w, grid_h, date_w) = (cols as f32 * cw, n as f32 * line, t.ty.width(&date, date_px, false));
        let (w, h) = (grid_w.max(date_w).ceil(), (grid_h + gap + date_px * 1.2).ceil());
        let pad = (sigma * 3.0).ceil() + 2.0;
        let mut canvas = Canvas::new((w + pad * 2.0) as usize, (h + pad * 2.0) as usize);
        let mut one = [0u8; 4];
        for (y, row) in grid.iter().enumerate() {
            for (x, &(ch, dim)) in row.iter().enumerate() {
                if ch == ' ' {
                    continue;
                }
                let mut st = Style::new(px, row_colour(&colours, y, n, dim, solid));
                st.bold = bold;
                if inside {
                    // from 15% to 85% of the letters' own height (about 1.32 of the font's size)
                    let top = pad + (line - px * 1.32) / 2.0;
                    st.colour = colours[0];
                    st.fade = Some((colours[1], top + px * 1.32 * 0.15, top + px * 1.32 * 0.85));
                    st.glow = Some((colours[1], 0.5));
                } else {
                    st.glow = Some((colours[1], 0.6));
                }
                t.ty.text(&mut canvas, ch.encode_utf8(&mut one), pad + x as f32 * cw, pad + y as f32 * line, line, &st);
            }
        }
        // the day and date under it, dimmer, at the corner's side
        let date_x = if right { pad + w - date_w } else { pad };
        t.ty.text(&mut canvas, &date, date_x, pad + grid_h + gap, date_px * 1.2, &Style::new(date_px, colours[1].map(|v| v * 0.65)));
        self.pic = Some(Placed::new(t, super::draw::Written { bitmap: canvas.finish(sigma), pad, w, h }));
        self.at = (if right { (view.w - EDGE_X) * d - w } else { EDGE_X * d }, if bottom { (view.h - EDGE_BOTTOM) * d - h } else { EDGE_TOP * d });
        changed
    }

    /// `shift`: how far OLED care has moved the picture, px
    pub fn items<'a>(&'a self, items: &mut Vec<Item<'a>>, shift: (f32, f32)) {
        if let (Some(pic), true) = (&self.pic, self.a > 0.0) {
            items.push(pic.item(self.at.0 + shift.0, self.at.1 + shift.1, self.a));
        }
    }
}
