// Find cursor: press Ctrl twice, or shake the mouse, and a light closes in on
// the cursor and fades. Drawn in characters above the windows for under two
// seconds, letting every click through; never over a fullscreen app.
//
// The host's cursor loop calls `cursor` 30 times a second. Ctrl counts only on
// its own: Ctrl+C then Ctrl+V is not "Ctrl twice".
//
// A Mac enlarges its pointer by itself when you shake the mouse (System
// Settings → Accessibility → Display), so there only Ctrl does it at first.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use afterglow_native::overlay::draw::Type;
use afterglow_native::toolart;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use super::{Tools, glass, one_of, screens};

pub const WHENS: &[&str] = &["both", "ctrl", "shake"];
pub const LOOKS: &[&str] = &["rings", "spotlight", "crosshair"];
pub const COLOURS: &[&str] = &["green", "wallpaper", "white"];
pub const SIZES: &[&str] = &["medium", "small", "large"];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Prefs {
    pub when: String,
    pub look: String,
    pub colour: String,
    pub size: String,
    /// above the windows; off: only where the desktop shows
    pub over: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { when: if cfg!(target_os = "macos") { "ctrl" } else { "both" }.into(), look: "rings".into(), colour: "green".into(), size: "medium".into(), over: true }
    }
}

impl Prefs {
    pub fn tidy(self) -> Prefs {
        Prefs { when: one_of(&self.when, WHENS), look: one_of(&self.look, LOOKS), colour: one_of(&self.colour, COLOURS), size: one_of(&self.size, SIZES), over: self.over }
    }
    fn radius(&self) -> f32 {
        match self.size.as_str() {
            "small" => 60.0,
            "large" => 150.0,
            _ => 100.0,
        }
    }
}

/// Two presses of Ctrl within this
const TWICE: Duration = Duration::from_millis(400);
/// A shake: this many turns back within SHAKE, each after a move of MOVE px
const TURNS: usize = 4;
const SHAKE: Duration = Duration::from_millis(700);
const MOVE: f64 = 6.0;

#[derive(Default)]
pub struct State {
    watch: Mutex<Watch>,
    showing: AtomicBool,
}

/// What the hands have been doing
#[derive(Default)]
struct Watch {
    ctrl: bool,
    /// the last press of Ctrl on its own
    pressed: Option<Instant>,
    last: Option<f64>,
    way: f64,
    turns: VecDeque<Instant>,
}

impl Watch {
    /// Is Ctrl `down`, and is nothing else (`alone`)? True on its second quick press.
    fn twice(&mut self, down: bool, alone: bool, now: Instant) -> bool {
        let was = std::mem::replace(&mut self.ctrl, down);
        if down && !alone {
            // part of a combination: this press doesn't count
            self.pressed = None;
            return false;
        }
        if !down || was {
            return false;
        }
        if self.pressed.take().is_some_and(|t| now - t < TWICE) {
            return true;
        }
        self.pressed = Some(now);
        false
    }

    /// The cursor is `x` px across. True when it has been shaken.
    fn shaken(&mut self, x: f64, now: Instant) -> bool {
        let dx = x - self.last.unwrap_or(x);
        if self.last.is_some() && dx.abs() <= MOVE {
            return false;
        }
        self.last = Some(x);
        if self.way * dx < 0.0 {
            self.turns.push_back(now);
        }
        self.way = dx.signum();
        while self.turns.front().is_some_and(|t| now - *t > SHAKE) {
            self.turns.pop_front();
        }
        let shaken = self.turns.len() >= TURNS;
        if shaken {
            self.turns.clear();
        }
        shaken
    }
}

pub fn cursor(app: &AppHandle, p: &Prefs, at: (f64, f64), down: bool) {
    let tools = app.state::<Tools>();
    let now = Instant::now();
    let hit = {
        let mut w = tools.find.watch.lock().unwrap();
        let ctrl = p.when != "shake" && crate::platform::ctrl_held();
        let twice = w.twice(ctrl, !(ctrl && (down || other_key_down())), now);
        // (dragging something back and forth isn't a shake)
        let shaken = p.when != "ctrl" && !down && w.shaken(at.0, now);
        twice || shaken
    };
    if hit {
        show(app, p, at);
    }
}

/// Is any key or button besides Ctrl down?
#[cfg(windows)]
fn other_key_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    // (0x11, 0xA2 and 0xA3 are Ctrl itself)
    (0x01..0xFF).filter(|k| !matches!(k, 0x11 | 0xA2 | 0xA3)).any(|k| unsafe { GetAsyncKeyState(k) } < 0)
}
#[cfg(target_os = "macos")]
use super::macos::other_key_down;
#[cfg(not(any(windows, target_os = "macos")))]
fn other_key_down() -> bool {
    false
}

/// Show it where the cursor is now ("try it", "find" in the panel)
pub fn here(app: &AppHandle) {
    if let Some(at) = screens::cursor(app) {
        show(app, &super::prefs(app).find, at);
    }
}

fn show(app: &AppHandle, p: &Prefs, at: (f64, f64)) {
    if crate::platform::fullscreen_app_in_front() || crate::platform::session_locked() || crate::screensaver::running() {
        return;
    }
    if !p.over && !screens::desktop_at(app, at) {
        return;
    }
    if app.state::<Tools>().find.showing.swap(true, Ordering::SeqCst) {
        return; // one at a time
    }
    let (app, p) = (app.clone(), p.clone());
    std::thread::spawn(move || {
        play(&app, &p);
        app.state::<Tools>().find.showing.store(false, Ordering::SeqCst);
    });
}

fn colour_of(app: &AppHandle, p: &Prefs) -> [f32; 3] {
    match p.colour.as_str() {
        "white" => [235.0, 245.0, 240.0],
        "wallpaper" => {
            let host = app.state::<crate::host::Host>();
            let s = host.settings.lock().unwrap();
            let tint = s.options.get(&s.wallpaper).and_then(|o| o.get("tint")).cloned().unwrap_or_default();
            afterglow_native::wallcolours::legible(afterglow_native::wallcolours::wall_colours(&s.wallpaper, &tint)[1]).map(|c| c as f32)
        }
        _ => super::focus::GREEN.map(|c| c as f32),
    }
}

/// One showing, following the cursor
fn play(app: &AppHandle, p: &Prefs) {
    let colour = colour_of(app, p);
    let (mut ty, r) = (Type::default(), p.radius());
    let t0 = Instant::now();
    let still = afterglow_native::motion::reduced();
    // the spotlight and the crosshair are pictures that only move and fade:
    // the monitor's scale they were made for, and their size
    let mut made: Option<(f64, i32, i32)> = None;
    loop {
        let age = t0.elapsed().as_secs_f32();
        if age >= toolart::FIND_SECS {
            break;
        }
        let Some(at) = screens::cursor(app) else { break };
        let Some((_, s)) = screens::under(app, at) else { break };
        let (x, y, d) = (at.0 as i32, at.1 as i32, s.scale as f32);
        let make = made.is_none_or(|(scale, ..)| scale != s.scale);
        match p.look.as_str() {
            "spotlight" => {
                let env = if age < 0.2 { age / 0.2 } else if age < 1.0 { 1.0 } else { (1.0 - (age - 1.0) / 0.6).max(0.0) };
                if make {
                    let art = toolart::spot(&mut ty, r * 0.45, d, colour);
                    made = Some((s.scale, art.w as i32, art.h as i32));
                    glass::with(app, |g| {
                        g.put(glass::FIND, glass::picture(x - art.w as i32 / 2, y - art.h as i32 / 2, art, 0.0));
                        for k in 1..=4 {
                            g.put(glass::FIND + k, glass::fill(x, y, 1, 1, [0, 0, 0], 0.0));
                        }
                    });
                }
                let (_, w, h) = made.unwrap_or_default();
                // the hole's picture, and the dark round it up to this monitor's sides
                let (l, t) = (x - w / 2, y - h / 2);
                let (sl, st, sr, sb) = (s.x, s.y, s.x + s.w as i32, s.y + s.h as i32);
                let (ct, cb) = (t.clamp(st, sb), (t + h).clamp(st, sb));
                let dark = [(sl, st, sr, ct), (sl, cb, sr, sb), (sl, ct, l.clamp(sl, sr), cb), ((l + w).clamp(sl, sr), ct, sr, cb)];
                glass::with(app, |g| {
                    g.place(glass::FIND, l, t, w as u32, h as u32);
                    g.alpha(glass::FIND, glass::byte(env));
                    for (k, (x0, y0, x1, y1)) in dark.into_iter().enumerate() {
                        let id = glass::FIND + 1 + k as u32;
                        g.place(id, x0, y0, (x1 - x0).max(0) as u32, (y1 - y0).max(0) as u32);
                        g.alpha(id, glass::byte(env * toolart::SPOT_DARK));
                    }
                });
            }
            "crosshair" => {
                let env = if age < 0.15 { age / 0.15 } else { (1.0 - (age - 0.15) / 1.4).max(0.0) };
                if make {
                    let (level, up) = (toolart::arms(&mut ty, r * 2.6, d, colour, true), toolart::arms(&mut ty, r * 2.6, d, colour, false));
                    made = Some((s.scale, level.w as i32, level.h as i32));
                    glass::with(app, |g| {
                        g.put(glass::FIND, glass::picture(x, y, level, 0.0));
                        g.put(glass::FIND + 1, glass::picture(x, y, up, 0.0));
                    });
                }
                let (_, long, thin) = made.unwrap_or_default();
                glass::with(app, |g| {
                    g.place(glass::FIND, x - long / 2, y - thin / 2, long as u32, thin as u32);
                    g.place(glass::FIND + 1, x - thin / 2, y - long / 2, thin as u32, long as u32);
                    g.alpha(glass::FIND, glass::byte(env));
                    g.alpha(glass::FIND + 1, glass::byte(env));
                });
            }
            _ => {
                // (less motion asked for: no rings closing in, only the glow)
                let art = toolart::rings(&mut ty, r, d, if still { age.max(0.85) } else { age }, colour);
                let half = art.w as i32 / 2;
                glass::with(app, |g| g.put(glass::FIND, glass::picture(x - half, y - half, art, 1.0)));
            }
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    glass::with(app, |g| (0..5).for_each(|k| g.drop_pane(glass::FIND + k)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_twice_quickly_and_only_by_itself() {
        let t = Instant::now();
        let ms = |n: u64| t + Duration::from_millis(n);
        let mut w = Watch::default();
        assert!(!w.twice(true, true, ms(0)));
        assert!(!w.twice(false, true, ms(60)));
        assert!(w.twice(true, true, ms(200)));
        // too slow
        let mut w = Watch::default();
        w.twice(true, true, ms(0));
        w.twice(false, true, ms(60));
        assert!(!w.twice(true, true, ms(700)));
        // Ctrl+C, Ctrl+V
        let mut w = Watch::default();
        w.twice(true, true, ms(0));
        w.twice(true, false, ms(30));
        w.twice(false, true, ms(90));
        assert!(!w.twice(true, true, ms(200)));
        // held down is one press
        let mut w = Watch::default();
        assert!((0..10).all(|n| !w.twice(true, true, ms(n * 33))));
    }

    #[test]
    fn a_shake_is_back_and_forth_quickly() {
        let t = Instant::now();
        let hit = |xs: &[f64], step: u64| {
            let mut w = Watch::default();
            xs.iter().enumerate().any(|(i, x)| w.shaken(*x, t + Duration::from_millis(i as u64 * step)))
        };
        assert!(hit(&[0.0, 90.0, 0.0, 90.0, 0.0, 90.0], 70));
        // slowly, or in one direction, or barely
        assert!(!hit(&[0.0, 90.0, 0.0, 90.0, 0.0, 90.0], 300));
        assert!(!hit(&[0.0, 90.0, 180.0, 270.0, 360.0, 450.0], 70));
        assert!(!hit(&[0.0, 4.0, 0.0, 4.0, 0.0, 4.0], 70));
    }
}
