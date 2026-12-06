//! The edge strips on Windows: thin see-through, click-through windows along
//! a side of a monitor's work area, drawn by `edge::Lights`. The app decides
//! when and where (src-tauri/src/edge.rs); this only makes, shows, draws and
//! closes them.
//!
//! Layered windows (WS_EX_LAYERED + UpdateLayeredWindow) with a premultiplied
//! BGRA picture drawn on the CPU: no graphics device at all, so a strip costs
//! its picture's memory (a 2560x130 strip: 1.3 MB) and nothing else. The
//! looks are soft light and a few characters; the CPU draws them in well
//! under a millisecond.
//!
//! One thread for every strip (a window's messages must be read on the thread
//! that made it); the app talks to it through `Strips`, which ends the thread
//! when dropped. The same API is meant for a Mac version (strips_macos.rs).

use crate::edge::{Canvas, Lights, Look};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, COLORREF, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WAIT_FAILED, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC, HGDIOBJ, SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateEventW, SetEvent};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// Where a strip goes: physical px on the virtual screen, and its monitor's scale
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub scale: f32,
}

/// Called (on the strips' thread) with a light the cursor rested on: seen
pub type OnSeen = Arc<dyn Fn(String) + Send + Sync>;

enum Msg {
    Add(u32, Rect, Sender<Result<(), String>>),
    Remove(u32),
    /// show the window (true), or hide it at once (false; otherwise a strip
    /// told `shown: false` fades out and hides itself)
    Window(u32, bool),
    Look(u32, Look),
    Pop(String),
    Cursor(u32, Option<(f32, f32)>),
    Quit,
}

/// A Win32 event, set whenever a message is sent, so the thread wakes
struct Bell(HANDLE);
unsafe impl Send for Bell {}
unsafe impl Sync for Bell {}

pub struct Strips {
    tx: Sender<Msg>,
    bell: Arc<Bell>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Strips {
    /// Starts the strips' thread (no windows yet)
    pub fn open(on_seen: OnSeen) -> Result<Strips, String> {
        let event = unsafe { CreateEventW(None, false, false, None) }.map_err(|e| format!("edge strips: {e}"))?;
        let bell = Arc::new(Bell(event));
        let (tx, rx) = mpsc::channel();
        let b = bell.clone();
        let thread = std::thread::Builder::new()
            .name("afterglow-edge".into())
            .spawn(move || {
                let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(rx, &b, on_seen)));
                if caught.is_err() {
                    eprintln!("afterglow: the edge strips' thread panicked");
                }
            })
            .map_err(|e| format!("edge strips: {e}"))?;
        Ok(Strips { tx, bell, thread: Some(thread) })
    }

    fn send(&self, msg: Msg) {
        let _ = self.tx.send(msg);
        unsafe {
            let _ = SetEvent(self.bell.0);
        }
    }

    /// Makes a strip's window (hidden until `window(id, true)`)
    pub fn add(&self, id: u32, rect: Rect) -> Result<(), String> {
        let (tx, rx) = mpsc::channel();
        self.send(Msg::Add(id, rect, tx));
        rx.recv_timeout(Duration::from_secs(3)).map_err(|_| "the edge strips' thread didn't answer".to_string())?
    }
    pub fn remove(&self, id: u32) {
        self.send(Msg::Remove(id));
    }
    /// Show a strip's window, or hide it at once
    pub fn window(&self, id: u32, show: bool) {
        self.send(Msg::Window(id, show));
    }
    pub fn look(&self, id: u32, look: Look) {
        self.send(Msg::Look(id, look));
    }
    /// Something new: its light swells on every strip
    pub fn pop(&self, source: &str) {
        self.send(Msg::Pop(source.to_string()));
    }
    /// The cursor in CSS px within strip `id` (None: not on it)
    pub fn cursor(&self, id: u32, at: Option<(f32, f32)>) {
        self.send(Msg::Cursor(id, at));
    }
    pub fn is_running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
}

impl Drop for Strips {
    fn drop(&mut self) {
        self.send(Msg::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        unsafe {
            let _ = CloseHandle(self.bell.0);
        }
    }
}

/// Does the system ask for less motion? (Settings → Accessibility → Animation effects off)
pub fn reduced_motion() -> bool {
    let mut on = windows::core::BOOL(1);
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    ok.is_ok() && !on.as_bool()
}

struct Strip {
    hwnd: HWND,
    rect: Rect,
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    lights: Lights,
    visible: bool,
    /// not handed to the window yet
    fresh: bool,
}

impl Strip {
    fn make(rect: Rect, still: bool) -> Result<Strip, String> {
        unsafe {
            let hinstance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
            let class = w!("AfterGlowEdge");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hinstance.into(), lpszClassName: class, ..Default::default() });
            let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let hwnd = CreateWindowExW(ex, class, w!("AfterGlow edge"), WS_POPUP, rect.x, rect.y, rect.w as i32, rect.h as i32, None, None, Some(hinstance.into()), None)
                .map_err(|e| format!("an edge window couldn't be made: {e}"))?;
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: rect.w as i32,
                    biHeight: -(rect.h as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(b) if !bits.is_null() => b,
                _ => {
                    let _ = DeleteDC(dc);
                    let _ = DestroyWindow(hwnd);
                    return Err("an edge window's picture couldn't be made".into());
                }
            };
            let old = SelectObject(dc, bitmap.into());
            Ok(Strip { hwnd, rect, dc, bitmap, old, bits: bits as *mut u8, lights: Lights::new(still), visible: false, fresh: true })
        }
    }

    fn pixels(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.rect.w as usize * self.rect.h as usize * 4) }
    }

    /// Draws a frame and hands it to the window; returns what was seen
    fn frame(&mut self, now: f64) -> Vec<String> {
        let (w, h, dpr) = (self.rect.w as usize, self.rect.h as usize, self.rect.scale as f64);
        let px = unsafe { std::slice::from_raw_parts_mut(self.bits, w * h * 4) };
        let seen = self.lights.frame(now, &mut Canvas { px, w, h, dpr });
        if let Some(d) = self.lights.dirty() {
            self.update(Some(d));
        }
        if self.lights.faded() {
            self.show(false);
        }
        seen
    }

    /// Hands the picture to the window: only the part that changed (`dirty`,
    /// x0 y0 x1 y1), or all of it (None, and always the first time)
    fn update(&mut self, dirty: Option<[usize; 4]>) {
        let dirty = if self.fresh { None } else { dirty };
        self.fresh = false;
        unsafe {
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            let at = POINT { x: self.rect.x, y: self.rect.y };
            let size = SIZE { cx: self.rect.w as i32, cy: self.rect.h as i32 };
            let from = POINT { x: 0, y: 0 };
            let rect = dirty.map(|[x0, y0, x1, y1]| RECT { left: x0 as i32, top: y0 as i32, right: x1 as i32, bottom: y1 as i32 });
            let info = UPDATELAYEREDWINDOWINFO {
                cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                hdcDst: HDC::default(),
                pptDst: &at,
                psize: &size,
                hdcSrc: self.dc,
                pptSrc: &from,
                crKey: COLORREF(0),
                pblend: &blend,
                dwFlags: ULW_ALPHA,
                prcDirty: rect.as_ref().map_or(std::ptr::null(), |r| r as *const RECT),
            };
            let _ = UpdateLayeredWindowIndirect(self.hwnd, &info);
        }
    }

    fn show(&mut self, on: bool) {
        if on == self.visible {
            return;
        }
        self.visible = on;
        unsafe {
            if on {
                // on top of other topmost windows too, never taking focus
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            } else {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }
}

impl Drop for Strip {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // never under the mouse, never activated
        WM_NCHITTEST => LRESULT(-1), // HTTRANSPARENT
        WM_MOUSEACTIVATE => LRESULT(3), // MA_NOACTIVATE
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

fn run(rx: Receiver<Msg>, bell: &Bell, on_seen: OnSeen) {
    let start = Instant::now();
    let ms = || start.elapsed().as_secs_f64() * 1000.0;
    let still = reduced_motion();
    let mut strips: HashMap<u32, Strip> = HashMap::new();
    loop {
        // the windows' own messages
        unsafe {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        // the app's
        loop {
            let msg = match rx.try_recv() {
                Ok(m) => m,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            };
            let now = ms();
            match msg {
                Msg::Add(id, rect, reply) => {
                    let made = Strip::make(rect, still).map(|s| {
                        strips.insert(id, s);
                    });
                    let _ = reply.send(made);
                }
                Msg::Remove(id) => {
                    strips.remove(&id);
                }
                Msg::Window(id, show) => {
                    if let Some(s) = strips.get_mut(&id) {
                        if show {
                            s.lights.running(true, now);
                        } else {
                            // clear it, so it doesn't flash its last frame when shown again
                            s.pixels().fill(0);
                            s.update(None);
                        }
                        s.show(show);
                    }
                }
                Msg::Look(id, look) => {
                    if let Some(s) = strips.get_mut(&id) {
                        if look.shown && !s.visible {
                            s.show(true);
                        }
                        s.lights.set(look, now);
                    }
                }
                Msg::Pop(source) => {
                    for s in strips.values_mut() {
                        s.lights.pop(&source, now);
                    }
                }
                Msg::Cursor(id, at) => {
                    if let Some(s) = strips.get_mut(&id) {
                        s.lights.cursor(at.map(|(x, y)| (x as f64, y as f64)), now);
                    }
                }
                Msg::Quit => return,
            }
        }
        // frames that are due
        let now = ms();
        let mut next: Option<f64> = None;
        for s in strips.values_mut() {
            if s.lights.due().is_some_and(|t| t <= now + 1.0) {
                for source in s.frame(now) {
                    on_seen(source);
                }
            }
            if let Some(t) = s.lights.due() {
                next = Some(next.map_or(t, |n: f64| n.min(t)));
            }
        }
        let wait = next.map_or(INFINITE_MS, |t| (t - ms()).clamp(0.0, 1000.0) as u32);
        unsafe {
            if MsgWaitForMultipleObjects(Some(&[bell.0]), false, wait, QS_ALLINPUT) == WAIT_FAILED {
                std::thread::sleep(Duration::from_millis(15));
            }
        }
    }
}

const INFINITE_MS: u32 = u32::MAX;
