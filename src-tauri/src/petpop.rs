// DeskPet above the windows: when a job's question has waited unanswered
// (45 s, then every 90 s, three times at most: jobs.rs), the pet steps out
// of the wallpaper for a moment, in its own corner of the monitor the
// cursor is on, so it's noticed while app windows hide the desktop. A click
// on it brings that job's window forward (jobs::open).
//
// Only with DeskPet on and its "steps out" option, and never over a
// fullscreen app, while AfterGlow is paused by hand or quiet, in Do Not
// Disturb (with its switch on), while OLED care rests the screen, or while
// nobody is at the computer: a question that came due meanwhile steps out
// once you're back.
//
// The window is native/src/petpop.rs. Windows only for now.

use std::sync::Mutex;
use std::time::Instant;

use tauri::{AppHandle, Manager};

use crate::host::Host;

/// How long the pet stays out (seconds)
const STAYS: f32 = 10.0;

#[derive(Default)]
pub struct Pops {
    #[cfg(windows)]
    window: Mutex<Option<afterglow_native::petpop::PetPop>>,
    /// The jobs the pet is out for, and until when
    out: Mutex<Option<(Vec<String>, Instant)>>,
}

/// May the pet step out now?
fn allowed(app: &AppHandle) -> bool {
    let host = app.state::<Host>();
    let (pet, quiet_dnd) = {
        let s = host.settings.lock().unwrap();
        (s.deskpet.clone(), s.quiet_dnd)
    };
    pet.on
        && pet.step_out
        && !crate::platform::fullscreen_app_in_front()
        && !host.user_paused.load(std::sync::atomic::Ordering::Relaxed)
        && !crate::host::resting_now(app)
        && !(quiet_dnd && crate::platform::do_not_disturb())
        && !crate::hover::quiet(app)
        && crate::platform::idle_seconds() < crate::signals::away_secs()
}

/// Each second (from jobs.rs): the pet goes back in once its questions are
/// answered, and steps out when one has waited long enough
pub fn tick(app: &AppHandle) {
    if !cfg!(windows) {
        return;
    }
    let pops = app.state::<Pops>();
    // (decided with `out` locked, acted on after: `show` takes the window first, then `out`)
    let answered = {
        let mut out = pops.out.lock().unwrap();
        match out.as_ref() {
            Some((ids, until)) => {
                let early = Instant::now() < *until;
                if early && (ids.is_empty() || crate::jobs::still_asking(app, ids)) {
                    return;
                }
                *out = None;
                early
            }
            None => false,
        }
    };
    if answered {
        hide(app);
    }
    if !allowed(app) {
        return;
    }
    let asking = crate::jobs::unanswered(app);
    if !asking.is_empty() {
        crate::alog!("afterglow: the pet steps out: {} unanswered", asking.len());
        show(app, asking, STAYS);
    }
}

#[cfg(windows)]
fn show(app: &AppHandle, jobs: Vec<(String, String)>, secs: f32) {
    use afterglow_native::petpop::{PetPop, Rect, Show};
    // the work area (no taskbar) of the monitor the cursor is on
    let monitors = app.available_monitors().unwrap_or_default();
    let cursor = app.cursor_position().ok();
    let under = |m: &&tauri::Monitor| {
        cursor.as_ref().is_some_and(|c| {
            let (x, y) = (c.x - m.position().x as f64, c.y - m.position().y as f64);
            x >= 0.0 && y >= 0.0 && x < m.size().width as f64 && y < m.size().height as f64
        })
    };
    let Some(monitor) = monitors.iter().find(under).or(monitors.first()) else { return };
    let a = monitor.work_area();
    let area = Rect { x: a.position.x, y: a.position.y, w: a.size.width, h: a.size.height, scale: monitor.scale_factor() as f32 };
    let (pet, wall, tint) = {
        let host = app.state::<Host>();
        let s = host.settings.lock().unwrap();
        let tint = s.options.get(&s.wallpaper).and_then(|o| o.get("tint")).cloned().unwrap_or_default();
        (s.deskpet.clone(), s.wallpaper.clone(), tint)
    };
    let colours = afterglow_native::wallcolours::wall_colours(&wall, &tint);
    let pops = app.state::<Pops>();
    let mut window = pops.window.lock().unwrap();
    if window.is_none() {
        let app = app.clone();
        // a click on a pet: its job's window comes forward
        match PetPop::open(std::sync::Arc::new(move |id: String| {
            crate::jobs::open(&app, &id);
        })) {
            Ok(w) => *window = Some(w),
            Err(e) => {
                crate::alog!("afterglow: {e}");
                return;
            }
        }
    }
    *pops.out.lock().unwrap() = Some((jobs.iter().map(|(id, _)| id.clone()).filter(|id| !id.is_empty()).collect(), Instant::now() + std::time::Duration::from_secs_f32(secs)));
    if let Some(w) = window.as_ref() {
        w.show(Show { area, corner: pet.corner, pet: pet.pet, jobs, colours, secs });
    }
}

#[cfg(windows)]
fn hide(app: &AppHandle) {
    if let Some(w) = app.state::<Pops>().window.lock().unwrap().as_ref() {
        w.hide();
    }
}

#[cfg(not(windows))]
fn show(_app: &AppHandle, _jobs: Vec<(String, String)>, _secs: f32) {}
#[cfg(not(windows))]
fn hide(_app: &AppHandle) {}

/// "try it" (Settings → corners → desk pet): the pet steps out once, as it
/// would for a question
#[tauri::command]
pub fn try_petpop(app: AppHandle) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("the pet only steps out above windows on Windows for now".into());
    }
    // (no job of that id: a click on it opens nothing)
    show(&app, vec![(String::new(), "your agent".into())], 6.0);
    Ok(())
}
