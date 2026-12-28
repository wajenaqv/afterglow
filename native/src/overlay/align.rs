//! The align tool's line (src-tauri/src/tools/align.rs, the "align" event):
//! one row of characters across every monitor, each part at its own height.
//! Brighter while Windows has the monitors where the line says.

use super::draw::{Canvas, Style, Written};
use super::focus::GREEN;
use super::quads::Item;
use super::{Placed, Tools, View};
use serde_json::Value;

#[derive(Default)]
pub struct Align {
    pub on: bool,
    /// px from the top of each monitor's picture (None: no line there)
    rows: Vec<Option<f32>>,
    lined: bool,
}

impl Align {
    pub fn told(&mut self, v: &Value) {
        self.on = v["on"].as_bool().unwrap_or(false);
        self.lined = v["lined"].as_bool().unwrap_or(false);
        self.rows = v["rows"].as_array().map(|r| r.iter().map(|y| y.as_f64().map(|y| y as f32)).collect()).unwrap_or_default();
    }
    fn row(&self, i: usize) -> Option<f32> {
        self.rows.get(i).copied().flatten().filter(|_| self.on)
    }
}

/// One monitor's part of the line
#[derive(Default)]
pub struct Part {
    pic: Option<Placed>,
    made: (u32, bool),
    row: Option<f32>,
}

impl Part {
    pub fn frame(&mut self, t: &mut Tools, a: &Align, i: usize, view: View) -> bool {
        let row = a.row(i);
        let mut changed = row != self.row;
        self.row = row;
        if row.is_none() {
            self.pic = None;
            return changed;
        }
        let w = (view.w * view.d).round();
        if self.pic.is_none() || self.made != (w as u32, a.lined) {
            self.made = (w as u32, a.lined);
            let (px, line, sigma) = (16.0 * view.d, 20.0 * view.d, 4.0 * view.d);
            let h = (line + sigma * 6.0).ceil();
            let cell = t.ty.cell(px, false);
            let mut cv = Canvas::new(w as usize, h as usize);
            let (a, glow) = if a.lined { (1.0, 1.0) } else { (0.7, 0.35) };
            let st = Style::new(px, GREEN).alpha(a).glow(GREEN, glow);
            t.ty.text(&mut cv, &"─".repeat((w / cell).ceil() as usize), 0.0, (h - line) / 2.0, line, &st);
            // (no room at the sides: the line runs off both)
            self.pic = Some(Placed::new(t, Written { bitmap: cv.finish(sigma), pad: 0.0, w, h }));
            changed = true;
        }
        changed
    }

    pub fn items<'a>(&'a self, items: &mut Vec<Item<'a>>) {
        if let (Some(pic), Some(row)) = (&self.pic, self.row) {
            items.push(pic.item(0.0, row - (pic.h / 2.0).round(), 1.0));
        }
    }
}
