// The see-through windows the tools draw in (native/src/glass.rs), kept in one
// place: made when the first is needed. Each tool has pane numbers of its own,
// so several can show at once.

use std::sync::{Arc, Mutex};

use afterglow_native::glass::{Event, Glass, Look, Pane, Takes};
use afterglow_native::toolart::Art;
use tauri::{AppHandle, Manager};

use super::Tools;

/// Pane numbers: each tool's first; its own ones count up from there
pub const FIND: u32 = 100;
pub const DOTS: u32 = 200;
pub const SWEEP: u32 = 300;
pub const LEVEL: u32 = 400;
pub const VEIL: u32 = 500;
pub const TESTS: u32 = 600;
pub const LENS: u32 = 700;
pub const LIST: u32 = 800;

#[derive(Default)]
pub struct Panes(Mutex<Option<Glass>>);

/// Do something with the panes. Where there can be none nothing happens.
pub fn with(app: &AppHandle, f: impl FnOnce(&Glass)) {
    let tools = app.state::<Tools>();
    let mut held = tools.glass.0.lock().unwrap();
    if held.is_none() {
        let a = app.clone();
        match Glass::open(Arc::new(move |e| heard(&a, e))) {
            Ok(g) => *held = Some(g),
            Err(e) => {
                crate::alog!("afterglow: tools: {e}");
                return;
            }
        }
    }
    if let Some(g) = held.as_ref() {
        f(g);
    }
}

/// On quit
pub fn close(app: &AppHandle) {
    let glass = app.state::<Tools>().glass.0.lock().unwrap().take();
    drop(glass);
}

/// A click or a key on a pane. Handled elsewhere: the panes' own thread
/// never waits on the app.
fn heard(app: &AppHandle, e: Event) {
    let app = app.clone();
    std::thread::spawn(move || {
        let id = match &e {
            Event::Click(id, ..) | Event::Cancel(id) | Event::Key(id, _) => *id,
        };
        if (TESTS..LENS).contains(&id) {
            super::screentests::heard(&app, e);
        } else if (LENS..LIST).contains(&id) {
            super::colour::heard(&app, e);
        }
    });
}

/// A picture that lets the mouse through, its top left at (x, y)
pub fn picture(x: i32, y: i32, art: Art, alpha: f32) -> Pane {
    Pane { x, y, w: art.w, h: art.h, alpha: byte(alpha), look: Look::Picture(art.px), takes: Takes::Nothing }
}

/// One flat colour that lets the mouse through
pub fn fill(x: i32, y: i32, w: u32, h: u32, rgb: [u8; 3], alpha: f32) -> Pane {
    Pane { x, y, w, h, alpha: byte(alpha), look: Look::Fill(rgb), takes: Takes::Nothing }
}

pub fn byte(alpha: f32) -> u8 {
    (alpha.clamp(0.0, 1.0) * 255.0).round() as u8
}
