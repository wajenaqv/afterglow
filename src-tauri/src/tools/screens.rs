// The monitors as every tool counts them: monitor 1 is the main one, the
// others follow from left to right.
//
// The tools work in one space for all monitors. On Windows that's the virtual
// screen's physical px. A Mac lays its screens out in points, and tells a
// screen's place in points times its OWN scale: a 1x screen to the right of a
// Retina one starts "inside" it. So there every screen is counted as if it
// were as sharp as the sharpest: `unit` px to a point on all of them, which
// is their `scale` too. Pictures made at that scale look right on each, and
// the panes (native/src/glass.rs) turn px back into points.

use afterglow_native::glass;
use tauri::AppHandle;

const MAC: bool = cfg!(target_os = "macos");

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    /// px in the tools' space
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub scale: f64,
    /// what the taskbar (the menu bar and the Dock) leaves of it (x, y, width, height)
    pub area: (i32, i32, u32, u32),
    /// as the system tells it: its place, its real px, and how many real px
    /// one of the tools' px is there (always 1 on Windows)
    pub place: (i32, i32),
    pub size: (u32, u32),
    pub real: f64,
}

impl Screen {
    pub fn has(&self, (x, y): (f64, f64)) -> bool {
        x >= self.x as f64 && y >= self.y as f64 && x < self.x as f64 + self.w as f64 && y < self.y as f64 + self.h as f64
    }

    /// A monitor as Tauri tells it, in a space of `unit` px a point (None: its own)
    fn of(place: (i32, i32), size: (u32, u32), area: (i32, i32, u32, u32), scale: f64, unit: Option<f64>) -> Screen {
        let scale = if scale > 0.0 { scale } else { 1.0 };
        let unit = unit.unwrap_or(scale);
        let f = unit / scale;
        let (at, long) = (|v: i32| (v as f64 * f).round() as i32, |v: u32| (v as f64 * f).round() as u32);
        Screen { x: at(place.0), y: at(place.1), w: long(size.0), h: long(size.1), scale: unit, area: (at(area.0), at(area.1), long(area.2), long(area.3)), place, size, real: 1.0 / f }
    }
}

pub fn all(app: &AppHandle) -> Vec<Screen> {
    let found = app.available_monitors().unwrap_or_default();
    let unit = MAC.then(|| found.iter().map(|m| m.scale_factor()).fold(1.0, f64::max));
    if let Some(unit) = unit {
        glass::set_unit(unit);
    }
    let mut list: Vec<Screen> = found.iter().map(|m| Screen::of((m.position().x, m.position().y), (m.size().width, m.size().height), crate::edge::work_area_of(m), m.scale_factor(), unit)).collect();
    sort(&mut list);
    list
}

/// (the main monitor's corner is the virtual screen's 0, 0)
fn sort(list: &mut [Screen]) {
    list.sort_by_key(|s| ((s.x, s.y) != (0, 0), s.x, s.y));
}

/// The one at a place, else the main one, and its number from 0
pub fn under(app: &AppHandle, at: (f64, f64)) -> Option<(usize, Screen)> {
    let list = all(app);
    let i = list.iter().position(|s| s.has(at)).unwrap_or(0);
    list.get(i).map(|s| (i, *s))
}

/// How many of the tools' px one of the system's is: its px on Windows (1),
/// its points on a Mac
pub fn unit(app: &AppHandle) -> f64 {
    if !MAC {
        return 1.0;
    }
    if glass::unit() <= 0.0 {
        all(app);
    }
    glass::unit().max(1.0)
}

/// A place as the host has the cursor (physical px; points on a Mac), in the tools' space
pub fn from_host(app: &AppHandle, at: (f64, f64)) -> (f64, f64) {
    let u = unit(app);
    (at.0 * u, at.1 * u)
}

/// Where the cursor is
pub fn cursor(app: &AppHandle) -> Option<(f64, f64)> {
    crate::host::cursor_now(app).map(|at| from_host(app, at))
}

/// Is the desktop itself under this place?
pub fn desktop_at(app: &AppHandle, at: (f64, f64)) -> bool {
    let u = unit(app);
    crate::platform::desktop_at(at.0 / u, at.1 / u)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_main_monitor_is_number_one() {
        let s = |x| Screen::of((x, if x == 0 { 0 } else { -400 }), (1920, 1080), (x, 0, 1920, 1040), 1.0, None);
        let mut list = [s(1920), s(-1920), s(0)];
        sort(&mut list);
        assert_eq!(list.map(|s| s.x), [0, -1920, 1920]);
    }

    #[test]
    fn windows_px_stay_as_they_are() {
        let s = Screen::of((2560, -400), (3840, 2160), (2560, -400, 3840, 2100), 1.5, None);
        assert_eq!((s.x, s.y, s.w, s.h, s.scale, s.real), (2560, -400, 3840, 2160, 1.5, 1.0));
    }

    #[test]
    fn a_macs_screens_never_overlap() {
        // a 1512 x 982 point MacBook at 2x, and a 1920 x 1080 one at 1x to its right
        let book = Screen::of((0, 0), (3024, 1964), (0, 66, 3024, 1800), 2.0, Some(2.0));
        let other = Screen::of((1512, -100), (1920, 1080), (1512, -75, 1920, 1000), 1.0, Some(2.0));
        assert_eq!((book.x, book.w, other.x, other.y, other.w, other.scale), (0, 3024, 3024, -200, 3840, 2.0));
        assert_eq!((other.area, other.size, other.real), ((3024, -150, 3840, 2000), (1920, 1080), 0.5));
        // 2500, 100 in points is on the second one only
        assert!(other.has((5000.0, 200.0)) && !book.has((5000.0, 200.0)));
    }
}
