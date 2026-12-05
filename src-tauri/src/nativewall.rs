// Wallpapers drawn natively (the `native/` crate: wgpu, no webview) instead of
// in host.html. Windows only for now, and only for the wallpapers that crate
// has (afterglow_native::scenes::ALL), behind a switch while the rest are moved over:
//
//   AFTERGLOW_NATIVE=1   draw those natively; every other wallpaper as before
//
// host.rs decides when (build_walls, sleep/wake, pause, the cursor) and calls
// in here; this file only passes things on to the walls' own thread.
//
// What sits in the corners (the clock, the hover corners, the now-playing card)
// and OLED care are drawn by the crate too (its `overlay`): the events a web
// wallpaper window hears are passed on as they are (`event`), and the walls
// ask the app what a corner would do through `Calls`.

use tauri::AppHandle;

use std::sync::atomic::{AtomicBool, Ordering};

/// The wallpaper showing is a native one (set by host::build_walls). True
/// also while its windows are asleep.
static MODE: AtomicBool = AtomicBool::new(false);

pub fn mode() -> bool {
    MODE.load(Ordering::Relaxed)
}

pub fn set_mode(on: bool) {
    MODE.store(on, Ordering::Relaxed);
}

#[cfg(windows)]
mod imp {
    use super::*;
    use afterglow_native::apps::Reaction;
    use afterglow_native::wall::{Calls, Msg, Options, Rect, Walls};
    use std::sync::Mutex;

    /// The native windows and their thread, while they're open
    static WALLS: Mutex<Option<Walls>> = Mutex::new(None);

    pub fn wanted(wall: &str) -> bool {
        std::env::var("AFTERGLOW_NATIVE").is_ok_and(|v| v == "1") && afterglow_native::scenes::by_name(wall).is_some()
    }

    /// The wallpaper's options as its web page would get them ("tint=cool&size=2"), as a map
    fn options(query: &str) -> afterglow_native::scenes::Opts {
        query.split('&').filter_map(|part| part.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    /// `label`: the wall's name in host.rs's list (its pause reasons are kept under it)
    pub fn open(app: &AppHandle, label: &str, screens: &[(i32, i32, u32, u32, f64)], wall: &str, query: &str, fps: u32) {
        close();
        let monitors = screens.iter().map(|&(x, y, w, h, scale)| Rect { x, y, w, h, scale: scale as f32 }).collect();
        let options = Options { scene: wall.to_string(), opts: options(query), monitors, behind_icons: true, fps: fps.max(1), stats: false };
        // the walls' thread calls this when the cursor has rested on a waiting app
        let a = app.clone();
        let on_seen = Box::new(move |source: &str| {
            crate::alog!("afterglow: native wall: {source} seen (the cursor rested on it)");
            crate::signals::dismiss_lantern(a.clone(), source.to_string());
        });
        // the hover corners and the now-playing card ask these (on a helper thread of the walls')
        let (a, label) = (app.clone(), label.to_string());
        let state = Box::new(move || serde_json::to_value(crate::hover::state_for(&a, &label)).unwrap_or_default());
        let a = app.clone();
        let act = Box::new(move |action: &str| crate::hover::hover_action(a.clone(), action.to_string()));
        let a = app.clone();
        let toggle = Box::new(move || crate::nowplaying::now_playing_toggle(a.clone()));
        let Some(walls) = Walls::open(options, Calls { seen: on_seen, state, act, toggle }) else { return };
        crate::alog!("afterglow: {wall} drawn natively on {} monitor(s)", screens.len());
        // the apps waiting right now (a web wallpaper asks for them when it loads)
        let waiting = crate::signals::lanterns(app).into_iter().map(|l| (l.source, l.colour)).collect();
        walls.send(Msg::Reaction(Reaction::Lanterns(waiting)));
        walls.send(Msg::Reaction(Reaction::Count(crate::signals::total(app))));
        *WALLS.lock().unwrap() = Some(walls);
    }

    pub fn close() {
        // taken out first, so the lock isn't held while the thread ends
        let walls = WALLS.lock().unwrap().take();
        if let Some(walls) = walls {
            walls.close();
        }
    }

    fn send(msg: Msg) {
        if let Some(walls) = WALLS.lock().unwrap().as_ref() {
            walls.send(msg);
        }
    }

    /// A reaction as the web wallpapers get it (signals.rs `Reaction` as JSON)
    pub fn reaction(value: &serde_json::Value) {
        let colour = |v: &serde_json::Value| -> Option<[u8; 3]> {
            let c = v.get("colour")?.as_array()?;
            Some([c.first()?.as_u64()? as u8, c.get(1)?.as_u64()? as u8, c.get(2)?.as_u64()? as u8])
        };
        let reaction = match value.get("type").and_then(|t| t.as_str()) {
            Some("pulse") => {
                let Some(colour) = colour(value) else { return };
                let source = value.get("source").and_then(|s| s.as_str()).unwrap_or("").to_string();
                let afterglow = value.get("afterglow").and_then(|a| a.as_f64()).unwrap_or(6.0) as f32;
                Reaction::Pulse { source, colour, afterglow }
            }
            Some("flash") => Reaction::Flash,
            Some("lanterns") => {
                let items = value.get("items").and_then(|i| i.as_array()).cloned().unwrap_or_default();
                Reaction::Lanterns(items.iter().filter_map(|l| Some((l.get("source")?.as_str()?.to_string(), colour(l)?))).collect())
            }
            Some("echo") => Reaction::Echo(value.get("on").and_then(|on| on.as_bool()).unwrap_or(false)),
            Some("count") => Reaction::Count(value.get("n").and_then(|n| n.as_u64()).unwrap_or(0) as u32),
            _ => return,
        };
        send(Msg::Reaction(reaction));
    }

    pub fn cursor(at: Option<(usize, f32, f32)>, ctrl: bool) {
        send(Msg::Cursor(at, ctrl));
    }

    /// What a web wallpaper window hears as an event: "clock", "hover", "nowplaying", "nowplaying-prefs", "oled"
    pub fn event(name: &str, value: serde_json::Value) {
        send(Msg::Event(name.to_string(), value));
    }

    pub fn paused(flags: Vec<bool>) {
        send(Msg::Paused(flags));
    }

    pub fn scene(wall: &str, query: &str, fps: u32) {
        send(Msg::Scene(wall.to_string(), options(query)));
        send(Msg::Fps(fps.max(1)));
    }
}

// macOS: no native walls yet, so nothing ever asks for them
#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn wanted(_wall: &str) -> bool {
        false
    }
    pub fn open(_app: &AppHandle, _label: &str, _screens: &[(i32, i32, u32, u32, f64)], _wall: &str, _query: &str, _fps: u32) {}
    pub fn event(_name: &str, _value: serde_json::Value) {}
    pub fn close() {}
    pub fn reaction(_value: &serde_json::Value) {}
    pub fn cursor(_at: Option<(usize, f32, f32)>, _ctrl: bool) {}
    pub fn paused(_flags: Vec<bool>) {}
    pub fn scene(_wall: &str, _query: &str, _fps: u32) {}
}

pub use imp::*;
