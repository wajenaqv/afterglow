// Icons: the desktop's icons hidden until you need them. On Windows with its
// own "show desktop icons" switch (the desktop's right-click menu, View). On a
// Mac that switch would start Finder again each time, so there the wallpaper
// is laid over the icons instead (native's `over_icons`), and nothing of the
// system's changes; it covers desktop widgets too. The icons and their places
// never change. Switched off, or when AfterGlow quits, they're showing again.
//
// They come back when you rest the cursor where they live (the left fifth of
// the main monitor, on a Mac the right one; dots beside the cursor count it down), click the bare
// desktop, or press a key; also while you drag something over the desktop.
// They go once the cursor has been off the desktop's icons for a while.
//
// The host's cursor loop calls `cursor` 30 times a second.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use afterglow_native::overlay::draw::Type;
use afterglow_native::toolart;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use super::{Tools, glass, keys_or, one_of, screens};

pub const BACKS: &[&str] = &["rest", "click", "key"];
const KEY: &str = "Ctrl+Alt+KeyD";
/// The choices of ms to rest, and of seconds until they hide again (0 = never)
pub const RESTS: &[u32] = &[500, 300, 1000];
pub const AGAINS: &[u32] = &[30, 10, 60, 0];
/// The icons live in this much of the main monitor, from the left (a Mac: from the right)
const ZONE: f64 = 0.2;
const DOTS: u32 = 6;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Prefs {
    pub back: String,
    pub rest_ms: u32,
    pub key: String,
    /// also while something is dragged over the desktop
    pub drag: bool,
    pub again: u32,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { back: "rest".into(), rest_ms: 500, key: KEY.into(), drag: true, again: 30 }
    }
}

impl Prefs {
    pub fn tidy(self) -> Prefs {
        Prefs {
            back: one_of(&self.back, BACKS),
            rest_ms: if RESTS.contains(&self.rest_ms) { self.rest_ms } else { RESTS[0] },
            key: keys_or(&self.key, KEY),
            drag: self.drag,
            again: if AGAINS.contains(&self.again) { self.again } else { AGAINS[0] },
        }
    }
}

#[derive(Default)]
pub struct State(Mutex<Watch>);

#[derive(Default)]
struct Watch {
    /// the icons show now, as far as this knows
    shown: bool,
    /// since when the cursor rests where they live
    since: Option<Instant>,
    /// when it was last there while they showed (or they were asked for)
    last: Option<Instant>,
    down: bool,
    /// the button went down away from the desktop: something may be dragged
    from_elsewhere: bool,
    dots: u32,
}

/// What one look finds
#[derive(Clone, Copy)]
struct Look {
    /// the bare desktop is under the cursor
    desktop: bool,
    /// ... where the icons live
    zone: bool,
    down: bool,
}

#[derive(PartialEq, Debug)]
enum Do {
    Nothing,
    Show,
    Hide,
}

impl Watch {
    /// One look: show or hide them? Counts the dots too.
    fn step(&mut self, p: &Prefs, l: Look, now: Instant) -> Do {
        let pressed = l.down && !std::mem::replace(&mut self.down, l.down);
        if pressed {
            self.from_elsewhere = !l.desktop;
        }
        let rest = Duration::from_millis(p.rest_ms as u64);
        self.dots = 0;
        if self.shown {
            self.since = None;
            // on the desktop anywhere with the button down (dragging, picking several) counts too
            if l.zone || (l.desktop && l.down) || self.last.is_none() {
                self.last = Some(now);
            }
            let over = p.again > 0 && self.last.is_some_and(|t| now - t >= Duration::from_secs(p.again as u64));
            if over {
                self.shown = false;
                return Do::Hide;
            }
            return Do::Nothing;
        }
        let mut show = false;
        if p.back == "rest" && l.zone && !l.down {
            let had = now - *self.since.get_or_insert(now);
            self.dots = ((had.as_secs_f32() / rest.as_secs_f32() * DOTS as f32).ceil() as u32).min(DOTS);
            show = had >= rest;
        } else {
            self.since = None;
        }
        show |= p.back == "click" && pressed && l.desktop;
        show |= p.drag && l.down && l.desktop && self.from_elsewhere;
        if show {
            (self.shown, self.last, self.since, self.dots) = (true, Some(now), None, 0);
            return Do::Show;
        }
        Do::Nothing
    }
}

pub fn cursor(app: &AppHandle, p: &Prefs, at: (f64, f64), down: bool) {
    let tools = app.state::<Tools>();
    let desktop = screens::desktop_at(app, at);
    let main = if desktop { screens::all(app).first().copied() } else { None };
    let zone = main.is_some_and(|s| s.has(at) && in_zone((at.0 - s.x as f64) / s.w as f64, cfg!(target_os = "macos")));
    let (what, before, dots) = {
        let mut w = tools.icons.0.lock().unwrap();
        let before = w.dots;
        (w.step(p, Look { desktop, zone, down }, Instant::now()), before, w.dots)
    };
    match what {
        Do::Show => show(true),
        Do::Hide => show(false),
        Do::Nothing => {}
    }
    if what != Do::Nothing {
        super::changed(app);
    }
    if dots > 0 {
        let d = main.map_or(1.0, |s| s.scale) as f32;
        let art = toolart::dots(&mut Type::default(), d, dots, super::focus::GREEN.map(|c| c as f32));
        glass::with(app, |g| g.put(glass::DOTS, glass::picture(at.0 as i32 + (12.0 * d) as i32, at.1 as i32 + (12.0 * d) as i32, art, 1.0)));
    } else if before > 0 {
        glass::with(app, |g| g.drop_pane(glass::DOTS));
    }
}

/// Is this share of the monitor's width where the icons live?
fn in_zone(across: f64, mac: bool) -> bool {
    if mac { across >= 1.0 - ZONE } else { across < ZONE }
}

/// Show them now, for a while (the key)
pub fn bring(app: &AppHandle) {
    {
        let tools = app.state::<Tools>();
        let mut w = tools.icons.0.lock().unwrap();
        (w.shown, w.last) = (true, Some(Instant::now()));
    }
    show(true);
    super::changed(app);
}

/// Show or hide them (the panel)
pub fn toggle(app: &AppHandle) -> bool {
    if !showing() {
        bring(app);
        return true;
    }
    app.state::<Tools>().icons.0.lock().unwrap().shown = false;
    show(false);
    super::changed(app);
    false
}

/// The tool was switched on (they hide) or off (they show again)
pub fn switch(app: &AppHandle, on: bool) {
    *app.state::<Tools>().icons.0.lock().unwrap() = Watch::default();
    show(!on);
    if !on {
        glass::with(app, |g| g.drop_pane(glass::DOTS));
    }
}

/// The desktop's own view, and the list of icons in it
#[cfg(windows)]
fn desktop_view() -> Option<(windows::Win32::Foundation::HWND, windows::Win32::Foundation::HWND)> {
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, FindWindowW};
    use windows::core::w;
    unsafe {
        // under Progman, or under one of the WorkerWs (it moves there once
        // something draws behind the icons, on Windows before 11 24H2)
        let list_of = |parent| {
            let view = FindWindowExW(Some(parent), None, w!("SHELLDLL_DefView"), None).ok()?;
            let list = FindWindowExW(Some(view), None, w!("SysListView32"), None).ok()?;
            Some((view, list))
        };
        if let Some(found) = FindWindowW(w!("Progman"), None).ok().and_then(list_of) {
            return Some(found);
        }
        let mut worker = None;
        while let Ok(next) = FindWindowExW(None, worker, w!("WorkerW"), None) {
            if let Some(found) = list_of(next) {
                return Some(found);
            }
            worker = Some(next);
        }
        None
    }
}

/// Are they showing now?
#[cfg(windows)]
pub fn showing() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    desktop_view().is_none_or(|(_, list)| unsafe { IsWindowVisible(list) }.as_bool())
}

/// Windows' switch, flipped only when it isn't already so
#[cfg(windows)]
pub fn show(on: bool) {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_COMMAND};
    /// what the desktop's View menu sends for "Show desktop icons"
    const TOGGLE: usize = 0x7402;
    let Some((view, _)) = desktop_view() else { return };
    if showing() != on {
        unsafe {
            let _ = SendMessageTimeoutW(view, WM_COMMAND, WPARAM(TOGGLE), LPARAM(0), SMTO_ABORTIFHUNG, 1000, None);
        }
    }
}

#[cfg(target_os = "macos")]
static COVERED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(target_os = "macos")]
pub fn showing() -> bool {
    !COVERED.load(std::sync::atomic::Ordering::SeqCst)
}
#[cfg(target_os = "macos")]
pub fn show(on: bool) {
    COVERED.store(!on, std::sync::atomic::Ordering::SeqCst);
    afterglow_native::wall::over_icons(!on);
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn showing() -> bool {
    true
}
#[cfg(not(any(windows, target_os = "macos")))]
pub fn show(_on: bool) {}

#[cfg(test)]
mod tests {
    use super::*;

    const AWAY: Look = Look { desktop: false, zone: false, down: false };
    const THERE: Look = Look { desktop: true, zone: true, down: false };
    const BARE: Look = Look { desktop: true, zone: false, down: false };

    #[test]
    fn the_icons_live_on_the_left_or_on_a_macs_right() {
        assert_eq!([0.1, 0.5, 0.9].map(|x| in_zone(x, false)), [true, false, false]);
        assert_eq!([0.1, 0.5, 0.9].map(|x| in_zone(x, true)), [false, false, true]);
    }

    #[test]
    fn resting_where_they_live_brings_them_and_leaving_hides_them() {
        let (p, t) = (Prefs::default(), Instant::now());
        let at = |ms: u64| t + Duration::from_millis(ms);
        let mut w = Watch::default();
        assert_eq!(w.step(&p, THERE, at(0)), Do::Nothing);
        assert_eq!(w.step(&p, THERE, at(300)), Do::Nothing);
        assert!(w.dots >= 3);
        // a break in it starts again
        w.step(&p, BARE, at(350));
        assert_eq!(w.step(&p, THERE, at(600)), Do::Nothing);
        assert_eq!(w.step(&p, THERE, at(1100)), Do::Show);
        // they stay while the cursor does, and 30 s after
        assert_eq!(w.step(&p, THERE, at(90_000)), Do::Nothing);
        assert_eq!(w.step(&p, AWAY, at(110_000)), Do::Nothing);
        assert_eq!(w.step(&p, AWAY, at(120_100)), Do::Hide);
    }

    #[test]
    fn never_again_means_never() {
        let (p, t) = (Prefs { again: 0, ..Prefs::default() }, Instant::now());
        let mut w = Watch { shown: true, last: Some(t), ..Watch::default() };
        assert_eq!(w.step(&p, AWAY, t + Duration::from_secs(90_000)), Do::Nothing);
    }

    #[test]
    fn a_click_or_something_dragged_in_brings_them() {
        let t = Instant::now();
        let p = Prefs { back: "click".into(), drag: false, ..Prefs::default() };
        let mut w = Watch::default();
        assert_eq!(w.step(&p, THERE, t), Do::Nothing);
        assert_eq!(w.step(&p, Look { down: true, ..BARE }, t), Do::Show);
        // dragged from a window onto the desktop
        let p = Prefs::default();
        let mut w = Watch::default();
        assert_eq!(w.step(&p, Look { down: true, ..AWAY }, t), Do::Nothing);
        assert_eq!(w.step(&p, Look { down: true, ..BARE }, t), Do::Show);
        // but a box drawn on the bare desktop isn't
        let mut w = Watch::default();
        assert_eq!(w.step(&p, Look { down: true, ..BARE }, t), Do::Nothing);
        assert_eq!(w.step(&p, Look { down: true, ..BARE }, t), Do::Nothing);
    }

    /// Windows' own answer on this PC: `cargo test --lib live_icons -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_icons() {
        println!("icons showing: {}", showing());
    }
}
