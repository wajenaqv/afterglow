// Settings' wallpaper pictures drawn natively (WS5-3; DEC-3: stills that
// animate on hover, frames copied into the page).
//
//   card_still       one still of a wallpaper with its options, as PNG bytes
//   card_live        start drawing one wallpaper at card size (the card under
//                    the cursor); one at a time, a new one replaces it
//   card_frame       its next frame, as RGBA bytes (the page puts them on a canvas)
//   card_live_stop   stop it
//
// They draw on the walls' graphics device, or on the CPU when the walls
// don't have one: never on a device of their own, which costs ~300 MB
// (afterglow_native::offscreen::Offscreen::on_walls, WS5-1's numbers).
// A wallpaper that is a web one here (or can't be drawn now) is an error
// whose text starts "web:", and the page draws it the web way, as before.

use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use tauri::ipc::Response;

/// What the preview thread is asked. A wallpaper's painter stays on the
/// thread that made it (painters aren't Send), so the live card lives there.
enum Job {
    Live { id: String, query: String, w: u32, h: u32, dpr: f32, reply: Sender<Result<Option<usize>, String>> },
    Frame(Sender<Result<Vec<u8>, String>>),
    Stop,
}

#[cfg(any(windows, target_os = "macos"))]
mod imp {
    use super::Job;
    use afterglow_native::offscreen::{self, Offscreen, Preview};
    use afterglow_native::scenes::Opts;
    use std::sync::mpsc::Receiver;
    use std::time::Instant;

    fn opts(query: &str) -> Opts {
        query.split('&').filter_map(|part| part.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    pub fn still(id: &str, query: &str, w: u32, h: u32, dpr: f32, at: f64) -> Result<Vec<u8>, String> {
        let shot = Offscreen::on_walls().still(id, &opts(query), w, h, dpr, at).map_err(|e| format!("web: {e}"))?;
        offscreen::png(shot.w, shot.h, &shot.rgba)
    }

    /// The preview thread: one live card at a time
    pub fn serve(jobs: Receiver<Job>) {
        let mut live: Option<(Offscreen, Preview, Instant)> = None;
        let mut rgba = Vec::new();
        for job in jobs {
            match job {
                Job::Live { id, query, w, h, dpr, reply } => {
                    live = None; // the last one's memory goes first
                    let mut off = Offscreen::on_walls();
                    let made = off.preview(&id, &opts(&query), w, h, dpr).map_err(|e| format!("web: {e}"));
                    let _ = reply.send(made.map(|p| {
                        let hue = p.hue();
                        live = Some((off, p, Instant::now()));
                        hue
                    }));
                }
                Job::Frame(reply) => {
                    let _ = reply.send(match live.as_mut() {
                        Some((off, preview, start)) => {
                            // the wallpaper's time runs from 20 s, as on the walls
                            let t = 20.0 + start.elapsed().as_secs_f64();
                            // a wallpaper that panics ends the preview, not the app
                            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| preview.frame(off, t, &mut rgba))) {
                                Ok(()) => Ok(rgba.clone()),
                                Err(_) => {
                                    live = None;
                                    Err("the wallpaper stopped".into())
                                }
                            }
                        }
                        None => Err("no card is live".into()),
                    });
                }
                Job::Stop => live = None,
            }
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    use super::Job;
    pub fn still(_id: &str, _query: &str, _w: u32, _h: u32, _dpr: f32, _at: f64) -> Result<Vec<u8>, String> {
        Err("web: no native wallpapers on this system".into())
    }
    pub fn serve(jobs: std::sync::mpsc::Receiver<Job>) {
        for job in jobs {
            match job {
                Job::Live { reply, .. } => drop(reply.send(Err("web: no native wallpapers on this system".into()))),
                Job::Frame(reply) => drop(reply.send(Err("no card is live".into()))),
                Job::Stop => {}
            }
        }
    }
}

/// Hand a job to the preview thread (started the first time)
fn ask(job: Job) {
    static JOBS: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
    let jobs = JOBS.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        let _ = std::thread::Builder::new().name("afterglow previews".into()).spawn(move || imp::serve(rx));
        Mutex::new(tx)
    });
    let _ = jobs.lock().unwrap_or_else(|e| e.into_inner()).send(job);
}

/// Wallpaper `id` with its options (`query`, as its web version takes them) at
/// `w` x `h` px, display scale `dpr`, scene time `at`: PNG bytes
#[tauri::command]
pub async fn card_still(id: String, query: String, w: u32, h: u32, dpr: f32, at: f64) -> Result<Response, String> {
    if let Some(why) = crate::nativewall::why_web(&id, &query) {
        return Err(format!("web: {why}"));
    }
    let png = tauri::async_runtime::spawn_blocking(move || imp::still(&id, &query, w.clamp(1, 4096), h.clamp(1, 4096), dpr, at)).await.map_err(|e| e.to_string())??;
    Ok(Response::new(png))
}

/// Start drawing wallpaper `id` at card size; `card_frame` gives its frames.
/// Returns the wallpaper's own hue, if it picks one (the corners page's clock matches it).
#[tauri::command]
pub async fn card_live(id: String, query: String, w: u32, h: u32, dpr: f32) -> Result<Option<usize>, String> {
    if let Some(why) = crate::nativewall::why_web(&id, &query) {
        ask(Job::Stop);
        return Err(format!("web: {why}"));
    }
    let (reply, answer) = mpsc::channel();
    ask(Job::Live { id, query, w: w.clamp(1, 1920), h: h.clamp(1, 1080), dpr, reply });
    tauri::async_runtime::spawn_blocking(move || answer.recv().unwrap_or_else(|_| Err("the previews stopped".into()))).await.map_err(|e| e.to_string())?
}

/// The live card's next frame: w x h x 4 bytes, red, green, blue, alpha
#[tauri::command]
pub async fn card_frame() -> Result<Response, String> {
    let (reply, answer) = mpsc::channel();
    ask(Job::Frame(reply));
    let rgba = tauri::async_runtime::spawn_blocking(move || answer.recv().unwrap_or_else(|_| Err("the previews stopped".into()))).await.map_err(|e| e.to_string())??;
    Ok(Response::new(rgba))
}

#[tauri::command]
pub fn card_live_stop() {
    ask(Job::Stop);
}

/// One clock style drawn for the clock page's tiles (WS5-5)
#[derive(serde::Serialize)]
pub struct ClockStyle {
    pub id: String,
    /// drawn in bold (all but the plain time)
    pub bold: bool,
    /// rows of [character, dim]
    pub rows: Vec<Vec<(char, bool)>>,
}

/// Every clock style, in Settings' order, showing `text` ("4:43") at `at`
/// (ms since 1970; the moving styles' moment), drawn by the corner clock's
/// own code (native clockstyles.rs). Empty where there is no native code:
/// the page draws them itself then.
#[tauri::command]
pub fn clock_styles(text: String, at: f64) -> Vec<ClockStyle> {
    #[cfg(any(windows, target_os = "macos"))]
    {
        use afterglow_native::scenes::clockstyles::{STYLES, bold, clock_grid};
        use afterglow_native::scenes::clocktime::Moment;
        let m = Moment::at_ms(at);
        STYLES.iter().map(|&id| ClockStyle { id: id.into(), bold: bold(id), rows: clock_grid(id, &text, at, &m, true) }).collect()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (text, at);
        Vec::new()
    }
}
