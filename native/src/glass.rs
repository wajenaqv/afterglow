//! See-through windows above everything, for the tools (src-tauri/src/tools/):
//! the rings that find the cursor, the screen tests, the colour lens, the
//! sound list, the line that says how bright a monitor is, the black veil.
//! The app says what to show, where, and draws the pictures (toolart.rs);
//! this makes the windows, moves them and says when one was clicked or a key
//! was pressed on it.
//!
//! A pane is either one flat colour (a whole monitor of it costs no memory)
//! or a premultiplied picture made on the CPU. Most let the mouse through and
//! never take the keyboard; a screen test and the colour picker take both.
//!
//! Everything here is in one space, `unit` px to a point. On Windows that's
//! the virtual screen's physical px. A Mac has no such space: it lays its
//! screens out in points, and a Retina screen beside an ordinary one has other
//! px. There the app picks a unit for all of them (tools/screens.rs).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

#[cfg(windows)]
#[path = "glass_windows.rs"]
mod window;
#[cfg(windows)]
pub use window::Glass;
#[cfg(target_os = "macos")]
#[path = "glass_macos.rs"]
mod window;
#[cfg(target_os = "macos")]
pub use window::{Glass, check};

static UNIT: AtomicU64 = AtomicU64::new(0);

/// How many px of the tools' space a point is, on a Mac (0 until it's set)
pub fn unit() -> f64 {
    f64::from_bits(UNIT.load(Relaxed))
}
pub fn set_unit(unit: f64) {
    UNIT.store(unit.to_bits(), Relaxed);
}

/// What a pane shows
#[derive(Clone)]
pub enum Look {
    /// one colour all over (red, green, blue)
    Fill([u8; 3]),
    /// width x height x 4 bytes: blue, green, red, alpha, premultiplied
    Picture(Vec<u8>),
}

/// What a pane takes from the mouse and the keyboard
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Takes {
    /// nothing: clicks go to whatever is under it
    Nothing,
    /// clicks and keys: it becomes the window in front
    All,
}

/// A window above the others, px in the tools' space (see the top)
#[derive(Clone)]
pub struct Pane {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    /// how much of it shows, 0 to 255
    pub alpha: u8,
    pub look: Look,
    pub takes: Takes,
}

/// What happened on a pane that takes the mouse and keys
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// a left click, px from the pane's top left
    Click(u32, i32, i32),
    /// a right click: every tool takes it as "stop"
    Cancel(u32),
    /// "space", "left", "right", "enter" or "escape"
    Key(u32, &'static str),
}

/// Called on the windows' own thread
pub type OnEvent = Arc<dyn Fn(Event) + Send + Sync>;

/// Anywhere else there are none: everything here does nothing
#[cfg(not(any(windows, target_os = "macos")))]
pub struct Glass;

#[cfg(not(any(windows, target_os = "macos")))]
impl Glass {
    pub fn open(_on_event: OnEvent) -> Result<Glass, String> {
        Err("not on this system".into())
    }
    pub fn put(&self, _id: u32, _pane: Pane) {}
    pub fn place(&self, _id: u32, _x: i32, _y: i32, _w: u32, _h: u32) {}
    pub fn alpha(&self, _id: u32, _alpha: u8) {}
    pub fn drop_pane(&self, _id: u32) {}
}
