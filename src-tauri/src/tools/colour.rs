// The colour picker (in the panel: "pick from screen"). The pixels under the
// cursor show larger, as characters, in a lens beside it; a click copies the
// middle one as #rrggbb, Esc or a right click stops.
//
// The screens are photographed once, at the start, and the lens reads that
// picture (it lives in memory only while you pick). An all but invisible
// window over everything takes the click, so whatever is under it isn't
// clicked too.
//
// On a Mac the picker is macOS' own (macos.rs `sample_colour`): a picture of
// the screen would need the permission to record it.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use afterglow_native::glass::{Event, Look, Pane, Takes};
use afterglow_native::overlay::draw::Type;
use afterglow_native::toolart::{self, LENS};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use super::{Tools, glass, screens};

const SHEET: u32 = glass::LENS;
#[cfg_attr(target_os = "macos", allow(dead_code))]
const LENS_PANE: u32 = glass::LENS + 1;
/// Kept in the panel
const RECENT: usize = 8;
/// It gives up by itself after this
#[cfg_attr(target_os = "macos", allow(dead_code))]
const LONGEST: Duration = Duration::from_secs(120);

/// The last few picked, newest first (settings.json `tools.colour`)
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Prefs {
    pub recent: Vec<String>,
}

impl Prefs {
    pub fn tidy(mut self) -> Prefs {
        self.recent.retain(|c| crate::apps::parse_colour(c).is_some());
        self.recent.truncate(RECENT);
        self
    }
    fn add(&mut self, colour: &str) {
        self.recent.retain(|c| c != colour);
        self.recent.insert(0, colour.to_string());
        self.recent.truncate(RECENT);
    }
}

#[derive(Default)]
pub struct State {
    shot: Mutex<Option<Shot>>,
    picking: AtomicBool,
    /// the one just picked, until something is done with it
    picked: Mutex<Option<String>>,
}

/// The virtual screen as it was: 4 bytes a pixel, blue first
struct Shot {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    px: Vec<u8>,
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
impl Shot {
    /// (black outside every monitor)
    fn at(&self, x: i32, y: i32) -> [u8; 3] {
        let (x, y) = (x - self.x, y - self.y);
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return [0; 3];
        }
        let i = (y as usize * self.w as usize + x as usize) * 4;
        [self.px[i + 2], self.px[i + 1], self.px[i]]
    }
    /// The lens's pixels, the middle one at (x, y)
    fn round(&self, x: i32, y: i32) -> Vec<[u8; 3]> {
        let half = LENS as i32 / 2;
        (-half..=half).flat_map(|dy| (-half..=half).map(move |dx| (dx, dy))).map(|(dx, dy)| self.at(x + dx, y + dy)).collect()
    }
}

#[cfg(windows)]
fn photograph() -> Option<Shot> {
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN};
    unsafe {
        let (x, y, w, h) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
        if w <= 0 || h <= 0 {
            return None;
        }
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(dc, bitmap.into());
        // (CAPTUREBLT: see-through windows too, as they look)
        let done = BitBlt(dc, 0, 0, w, h, Some(screen), x, y, SRCCOPY | CAPTUREBLT).is_ok();
        SelectObject(dc, old);
        let mut px = vec![0u8; w as usize * h as usize * 4];
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        let lines = if done { GetDIBits(dc, bitmap, 0, h as u32, Some(px.as_mut_ptr() as *mut _), &mut info, DIB_RGB_COLORS) } else { 0 };
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        (lines == h).then_some(Shot { x, y, w, h, px })
    }
}
#[cfg(not(windows))]
fn photograph() -> Option<Shot> {
    None
}

/// Start picking
#[cfg(target_os = "macos")]
pub fn begin(app: &AppHandle) -> Result<(), String> {
    if app.state::<Tools>().colour.picking.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    forget(app);
    let a = app.clone();
    app.run_on_main_thread(move || {
        super::macos::sample_colour(move |rgb| {
            // (off the main thread: saving and the panel wait for it)
            let a = a.clone();
            std::thread::spawn(move || {
                a.state::<Tools>().colour.picking.store(false, Ordering::SeqCst);
                if let Some([r, g, b]) = rgb {
                    take(&a, &format!("#{r:02x}{g:02x}{b:02x}"));
                    super::panel::open(&a, None);
                }
            });
        })
    })
    .map_err(|e| e.to_string())
}

/// Start picking
#[cfg(not(target_os = "macos"))]
pub fn begin(app: &AppHandle) -> Result<(), String> {
    let tools = app.state::<Tools>();
    if tools.colour.picking.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    *tools.colour.picked.lock().unwrap() = None;
    let app = app.clone();
    std::thread::spawn(move || {
        // the panel has just closed: it mustn't be in the picture
        std::thread::sleep(Duration::from_millis(180));
        lens(&app);
        glass::with(&app, |g| {
            g.drop_pane(LENS_PANE);
            g.drop_pane(SHEET);
        });
        let tools = app.state::<Tools>();
        *tools.colour.shot.lock().unwrap() = None;
        tools.colour.picking.store(false, Ordering::SeqCst);
        if tools.colour.picked.lock().unwrap().is_some() {
            // back to the panel, to say what it's for
            super::panel::open(&app, None);
        }
    });
    Ok(())
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
/// Follow the cursor until something is picked or it's called off
fn lens(app: &AppHandle) {
    let Some(shot) = photograph() else {
        crate::alog!("afterglow: colour picker: the screen couldn't be read");
        return;
    };
    let sheet = Pane { x: shot.x, y: shot.y, w: shot.w as u32, h: shot.h as u32, alpha: 1, look: Look::Fill([0, 0, 0]), takes: Takes::All };
    let tools = app.state::<Tools>();
    *tools.colour.shot.lock().unwrap() = Some(shot);
    glass::with(app, |g| g.put(SHEET, sheet));
    let (mut ty, t0, mut last) = (Type::default(), Instant::now(), None);
    while tools.colour.picking.load(Ordering::SeqCst) && t0.elapsed() < LONGEST {
        let Some(at) = screens::cursor(app) else { break };
        let here = (at.0 as i32, at.1 as i32);
        if last != Some(here) {
            last = Some(here);
            let px = tools.colour.shot.lock().unwrap().as_ref().map(|s| s.round(here.0, here.1));
            if let (Some(px), Some((_, s))) = (px, screens::under(app, at)) {
                let art = toolart::lens(&mut ty, s.scale as f32, &px);
                // beside the cursor, on the side with room
                let gap = (22.0 * s.scale) as i32;
                let x = if here.0 + gap + art.w as i32 > s.x + s.w as i32 { here.0 - gap - art.w as i32 } else { here.0 + gap };
                let y = if here.1 + gap + art.h as i32 > s.y + s.h as i32 { here.1 - gap - art.h as i32 } else { here.1 + gap };
                glass::with(app, |g| g.put(LENS_PANE, glass::picture(x, y, art, 1.0)));
            }
        }
        std::thread::sleep(Duration::from_millis(16));
    }
}

/// A click on the sheet takes the colour there; anything else calls it off
pub fn heard(app: &AppHandle, e: Event) {
    let tools = app.state::<Tools>();
    let took = match e {
        Event::Click(SHEET, x, y) => tools.colour.shot.lock().unwrap().as_ref().map(|s| s.at(s.x + x, s.y + y)),
        Event::Key(_, "enter" | "space") => {
            let at = screens::cursor(app);
            tools.colour.shot.lock().unwrap().as_ref().zip(at).map(|(s, at)| s.at(at.0 as i32, at.1 as i32))
        }
        Event::Key(_, "left" | "right") | Event::Click(..) => return,
        _ => None,
    };
    if let Some([r, g, b]) = took {
        take(app, &format!("#{r:02x}{g:02x}{b:02x}"));
    }
    tools.colour.picking.store(false, Ordering::SeqCst);
}

/// Copy a colour, remember it, and offer what it's for (one just picked, or
/// a dot in the panel)
pub fn take(app: &AppHandle, colour: &str) {
    copy(colour);
    super::change(app, |p| p.colour.add(colour));
    *app.state::<Tools>().colour.picked.lock().unwrap() = Some(colour.to_string());
    super::changed(app);
}

pub fn picked(app: &AppHandle) -> Option<String> {
    app.state::<Tools>().colour.picked.lock().unwrap().clone()
}

/// Nothing more to do with it (used, or the panel closed)
pub fn forget(app: &AppHandle) {
    *app.state::<Tools>().colour.picked.lock().unwrap() = None;
}

/// "use for: clock corners an app". What was done, in words; an app: its page opens
pub fn use_for(app: &AppHandle, what: &str) -> Result<String, String> {
    let colour = picked(app).or_else(|| super::prefs(app).colour.recent.first().cloned()).ok_or("pick a colour first")?;
    let said = match what {
        "clock" => {
            let mut clock = app.state::<crate::host::Host>().settings.lock().unwrap().clock.clone();
            clock.colour = colour.clone();
            crate::extras::set_clock(app.clone(), clock)?;
            format!("{colour} is now the clock's colour")
        }
        "corners" => {
            let mut hover = app.state::<crate::host::Host>().settings.lock().unwrap().hover.clone();
            hover.colour = colour.clone();
            crate::hover::set_hover(app.clone(), hover);
            format!("{colour} is now the corners' colour")
        }
        w if w.contains("app") => {
            // (copied already: paste it on the app's row)
            crate::tray::show_settings_soon(app, "apps");
            format!("{colour} is copied: choose the app in Settings")
        }
        _ => return Err("use it for: clock, corners or an app".into()),
    };
    forget(app);
    Ok(said)
}

#[cfg(windows)]
fn copy(text: &str) {
    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        // (another app may have it open for a moment)
        if !(0..10).any(|_| OpenClipboard(None).is_ok() || { std::thread::sleep(Duration::from_millis(20)); false }) {
            crate::alog!("afterglow: colour picker: the clipboard is in use");
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) {
            let to = GlobalLock(memory) as *mut u16;
            if !to.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), to, wide.len());
                let _ = GlobalUnlock(memory);
                // (the clipboard owns it from here, unless it refused)
                if SetClipboardData(CF_UNICODETEXT, Some(HANDLE(memory.0))).is_err() {
                    let _ = GlobalFree(Some(memory));
                }
            }
        }
        let _ = CloseClipboard();
    }
}
#[cfg(target_os = "macos")]
use super::macos::copy;
#[cfg(not(any(windows, target_os = "macos")))]
fn copy(_text: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_eight_are_kept_once_each() {
        let mut p = Prefs::default();
        (0..12).for_each(|n| p.add(&format!("#0000{n:02x}")));
        p.add("#000009");
        assert_eq!((p.recent.len(), p.recent[0].as_str()), (8, "#000009"));
        assert_eq!(p.recent.iter().filter(|c| *c == "#000009").count(), 1);
        let p = Prefs { recent: vec!["red".into(), "#33ff99".into()] }.tidy();
        assert_eq!(p.recent, ["#33ff99"]);
    }

    #[test]
    fn the_lens_reads_round_the_cursor() {
        // a 4 x 2 picture whose top left is at (-2, 5)
        let mut px = vec![0u8; 4 * 2 * 4];
        px[4..7].copy_from_slice(&[1, 2, 3]);
        let s = Shot { x: -2, y: 5, w: 4, h: 2, px };
        assert_eq!(s.at(-1, 5), [3, 2, 1]);
        assert_eq!(s.at(50, 5), [0; 3]);
        let round = s.round(-1, 5);
        assert_eq!((round.len(), round[LENS * LENS / 2]), (LENS * LENS, [3, 2, 1]));
    }
}
