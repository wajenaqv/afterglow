// The tools' panel by the tray icon (panel.html, src/panel.js): the tools that
// are switched on, a click or a typed line each, without opening Settings. A
// left click on the tray icon opens it on Windows, "Tools" in its menu or the
// key anywhere.
//
// Like Settings it only exists while it's open: made when asked for, gone when
// you click elsewhere. The page measures itself (`panel_fit`), then it shows:
// no empty box first.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

use super::screens::{self, Screen};
use super::{Tools, batteries, colour, focus, icons, line, monitors, screentests, sound};
use crate::tray;

const LABEL: &str = "panel";
/// Its width, and how far from the edges of the work area, CSS px
const WIDTH: f64 = 440.0;
const AWAY: f64 = 12.0;
/// A click on the tray icon takes the focus first, which closes the panel:
/// that click mustn't open it again
const JUST: Duration = Duration::from_millis(400);

#[derive(Default)]
pub struct State {
    /// The tray icon was clicked here (None: opened by its key)
    at: Mutex<Option<(f64, f64)>>,
    closed: Mutex<Option<Instant>>,
    /// It's on the screen: losing the focus now means a click elsewhere
    shown: AtomicBool,
}

pub fn toggle(app: &AppHandle, at: Option<(f64, f64)>) {
    if app.get_webview_window(LABEL).is_some() {
        return close(app);
    }
    if app.state::<Tools>().panel.closed.lock().unwrap().is_some_and(|t| t.elapsed() < JUST) {
        return;
    }
    open(app, at);
}

/// From any thread. Made once no other webview is (tray.rs BUILDING says why).
pub fn open(app: &AppHandle, at: Option<(f64, f64)>) {
    *app.state::<Tools>().panel.at.lock().unwrap() = at;
    let app = app.clone();
    std::thread::spawn(move || {
        for _ in 0..150 {
            if tray::READY.load(Ordering::SeqCst) && !tray::BUILDING.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let a = app.clone();
        let _ = app.run_on_main_thread(move || build(&a));
    });
}

fn build(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.set_focus();
        return;
    }
    if tray::BUILDING.swap(true, Ordering::SeqCst) {
        return open(app, *app.state::<Tools>().panel.at.lock().unwrap());
    }
    let theme = app.state::<crate::host::Host>().settings.lock().unwrap().theme.clone();
    app.state::<Tools>().panel.shown.store(false, Ordering::SeqCst);
    let built = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("panel.html".into()))
        .title("AfterGlow tools")
        .inner_size(WIDTH, 420.0)
        .decorations(false)
        // (it draws its own edge; Windows' shadow would count in its size)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        // (shown once it knows its size: panel_fit)
        .visible(false)
        // one of settings.rs THEMES, so it needs no escaping
        .initialization_script(format!("window.__AFTERGLOW_THEME__ = \"{theme}\";"))
        .background_color(tray::settings_background(&theme))
        .build();
    tray::BUILDING.store(false, Ordering::SeqCst);
    match built {
        Ok(window) => {
            crate::webviews::ends_with_us(&window);
            let app = app.clone();
            window.on_window_event(move |event| match event {
                tauri::WindowEvent::Focused(false) if app.state::<Tools>().panel.shown.load(Ordering::SeqCst) => left(&app),
                tauri::WindowEvent::Destroyed => colour::forget(&app),
                _ => {}
            });
        }
        Err(e) => {
            crate::alog!("afterglow: could not open the tools panel: {e}");
            // (a click should never do nothing)
            tray::show_settings_soon(app, "tools");
        }
    }
}

/// It lost the focus: shut it, unless the focus only went from the window to
/// the page inside it
fn left(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        if app.get_webview_window(LABEL).is_some_and(|w| !w.is_focused().unwrap_or(false)) {
            close(&app);
        }
    });
}

pub fn close(app: &AppHandle) {
    let Some(window) = app.get_webview_window(LABEL) else { return };
    *app.state::<Tools>().panel.closed.lock().unwrap() = Some(Instant::now());
    // (not inside the window's own event)
    let _ = app.run_on_main_thread(move || {
        let _ = window.destroy();
    });
}

/// Where a panel this big goes: its bottom right corner in the work area's by
/// the tray (the middle of it over the click), or at the top where the
/// taskbar is up there
fn place(area: (i32, i32, u32, u32), full: (i32, i32, u32, u32), size: (i32, i32), away: i32, click: Option<i32>) -> (i32, i32) {
    let (left, right) = (area.0 + away, area.0 + area.2 as i32 - size.0 - away);
    let x = click.map_or(right, |c| (c - size.0 / 2).clamp(left.min(right), right));
    let y = if area.1 > full.1 { area.1 + away } else { area.1 + area.3 as i32 - size.1 - away };
    (x, y.max(area.1))
}

/// The page has measured itself: size, place, show
#[tauri::command]
pub fn panel_fit(app: AppHandle, height: f64) {
    let Some(window) = app.get_webview_window(LABEL) else { return };
    let click = *app.state::<Tools>().panel.at.lock().unwrap();
    let screen = click.or_else(|| screens::cursor(&app)).and_then(|at| screens::under(&app, at)).map(|s| s.1).or_else(|| screens::all(&app).first().copied());
    let Some(Screen { x, y, w, h, scale, area, .. }) = screen else { return };
    let height = height.clamp(80.0, area.3 as f64 / scale - 2.0 * AWAY);
    let px = |v: f64| (v * scale).round() as i32;
    let (left, top) = place(area, (x, y, w, h), (px(WIDTH), px(height)), px(AWAY), click.map(|c| c.0 as i32));
    // (a Mac takes its points)
    let _ = if cfg!(target_os = "macos") { window.set_position(LogicalPosition::new(left as f64 / scale, top as f64 / scale)) } else { window.set_position(PhysicalPosition::new(left, top)) };
    let _ = window.set_size(LogicalSize::new(WIDTH, height));
    if !window.is_visible().unwrap_or(true) {
        let _ = window.show();
        let _ = window.set_focus();
        // (from here on: while it's made it gets the focus and loses it again)
        app.state::<Tools>().panel.shown.store(true, Ordering::SeqCst);
    }
}

/// Everything the panel shows. Only the tools that are on, and the timer and
/// the colours, which have no switch.
#[tauri::command(async)]
pub fn panel_state(app: AppHandle) -> Value {
    let p = super::prefs(&app);
    let on: Vec<&str> = super::IDS.iter().copied().filter(|id| p.is_on(id)).collect();
    let when = |id: &str, f: &dyn Fn() -> Value| if p.is_on(id) { f() } else { Value::Null };
    json!({
        "on": on,
        "more": super::IDS.len() - on.len(),
        "focus": focus::state(&app),
        "minutes": p.focus.minutes,
        "monitors": when("monitors", &|| {
            let s = monitors::state(&app);
            json!({ "monitors": s["monitors"], "modes": p.monitors.modes.iter().map(|m| m.name.clone()).collect::<Vec<_>>(), "together": p.monitors.together, "last": s["last"] })
        }),
        "sound": when("sound", &|| {
            let s = sound::state(&app);
            json!({ "main": s["main"], "outs": sound::shown(&app), "rules": s["rules"], "names": p.sound.outs.iter().map(|o| json!([o.id, o.name])).collect::<Vec<_>>() })
        }),
        "awake": when("awake", &|| json!({ "choice": app.state::<crate::awake::Keeper>().choice(), "word": crate::awake::word(&app) })),
        "batteries": when("batteries", &|| json!(batteries::for_corner(&app).list)),
        "icons": when("icons", &|| json!(icons::showing())),
        "tests": when("tests", &|| json!(screentests::names().map(|(id, name)| json!([id, name])).collect::<Vec<_>>())),
        "colours": p.colour.recent,
        "picked": colour::picked(&app),
    })
}

/// What a line being typed could become: [line, what it does]
#[tauri::command(async)]
pub fn panel_suggest(app: AppHandle, typed: String) -> Vec<(String, String)> {
    line::suggest(&app, &typed)
}

/// Do a line, typed or a button's
#[tauri::command(async)]
pub fn panel_run(app: AppHandle, line: String) -> Result<String, String> {
    // these need the screen without the panel on it
    let first = line.trim_start().to_lowercase();
    if ["pick", "find", "test"].iter().any(|w| first.starts_with(w)) && line::ready(&app, &line).is_ok() {
        close(&app);
    }
    let said = line::run(&app, &line);
    super::changed(&app);
    said
}

/// A colour's dot: copied, and what is it for
#[tauri::command(async)]
pub fn panel_take(app: AppHandle, colour: String) {
    if super::prefs(&app).colour.recent.contains(&colour) {
        colour::take(&app, &colour);
    }
}

/// Go to a page of Settings ("" = where it would open)
#[tauri::command]
pub fn panel_page(app: AppHandle, page: String) {
    close(&app);
    tray::show_settings_soon(&app, &page);
}

#[tauri::command]
pub fn panel_close(app: AppHandle) {
    close(&app);
}

#[cfg(test)]
mod tests {
    use super::place;

    #[test]
    fn it_stands_by_the_tray_and_on_the_screen() {
        // taskbar at the bottom: above it, on the right; over the click when there's room
        let (full, area) = ((0, 0, 2560, 1440), (0, 0, 2560, 1392));
        assert_eq!(place(area, full, (440, 500), 12, None), (2108, 880));
        assert_eq!(place(area, full, (440, 500), 12, Some(2300)), (2080, 880));
        assert_eq!(place(area, full, (440, 500), 12, Some(2550)), (2108, 880));
        // taskbar at the top: under it
        assert_eq!(place((0, 48, 2560, 1392), full, (440, 500), 12, None), (2108, 60));
        // a panel taller than the screen starts at its top
        assert_eq!(place(area, full, (440, 1500), 12, None).1, 0);
    }
}
