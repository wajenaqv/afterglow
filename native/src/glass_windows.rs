//! glass.rs's windows on Windows: layered ones, always on top, made and moved
//! by one thread of their own (a window's messages must be read on the thread
//! that made it). The thread sleeps while nothing is asked of it.

use super::*;
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use windows::Win32::Foundation::{COLORREF, CloseHandle, HANDLE, HWND, LPARAM, LRESULT, POINT, SIZE, WAIT_FAILED, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateEventW, SetEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

enum Msg {
    Put(u32, Pane),
    Place(u32, i32, i32, u32, u32),
    Alpha(u32, u8),
    Drop(u32),
    Quit,
}

/// A Win32 event, set whenever a message is sent, so the thread wakes
struct Bell(HANDLE);
unsafe impl Send for Bell {}
unsafe impl Sync for Bell {}

pub struct Glass {
    tx: Sender<Msg>,
    bell: Arc<Bell>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Glass {
    /// Starts the thread (no windows yet)
    pub fn open(on_event: OnEvent) -> Result<Glass, String> {
        let event = unsafe { CreateEventW(None, false, false, None) }.map_err(|e| format!("the tools' windows: {e}"))?;
        let bell = Arc::new(Bell(event));
        let (tx, rx) = mpsc::channel();
        let b = bell.clone();
        let thread = std::thread::Builder::new()
            .name("afterglow-tools".into())
            .spawn(move || {
                let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(rx, &b, on_event)));
                if caught.is_err() {
                    eprintln!("afterglow: the tools' windows' thread panicked");
                }
            })
            .map_err(|e| format!("the tools' windows: {e}"))?;
        Ok(Glass { tx, bell, thread: Some(thread) })
    }

    fn send(&self, msg: Msg) {
        let _ = self.tx.send(msg);
        unsafe {
            let _ = SetEvent(self.bell.0);
        }
    }

    /// Show a pane, in place of the one with this id
    pub fn put(&self, id: u32, pane: Pane) {
        self.send(Msg::Put(id, pane));
    }
    /// Move a pane (and stretch it, when it is one flat colour)
    pub fn place(&self, id: u32, x: i32, y: i32, w: u32, h: u32) {
        self.send(Msg::Place(id, x, y, w, h));
    }
    pub fn alpha(&self, id: u32, alpha: u8) {
        self.send(Msg::Alpha(id, alpha));
    }
    pub fn drop_pane(&self, id: u32) {
        self.send(Msg::Drop(id));
    }
}

impl Drop for Glass {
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

thread_local! {
    /// What `wndproc` heard since the thread last looked: which window, and what
    static HEARD: std::cell::RefCell<Vec<(isize, Heard)>> = const { std::cell::RefCell::new(Vec::new()) };
}

enum Heard {
    Click(i32, i32),
    Cancel,
    Key(&'static str),
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let hear = |h: Heard| HEARD.with(|list| list.borrow_mut().push((hwnd.0 as isize, h)));
    match msg {
        WM_LBUTTONDOWN => {
            hear(Heard::Click((lp.0 & 0xffff) as i16 as i32, ((lp.0 >> 16) & 0xffff) as i16 as i32));
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            hear(Heard::Cancel);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let key = match VIRTUAL_KEY(wp.0 as u16) {
                VK_SPACE => "space",
                VK_RIGHT => "right",
                VK_LEFT => "left",
                VK_RETURN => "enter",
                VK_ESCAPE => "escape",
                _ => return LRESULT(0),
            };
            hear(Heard::Key(key));
            LRESULT(0)
        }
        // closed only by the app (Alt+F4 stops the tool, as Esc does)
        WM_CLOSE => {
            hear(Heard::Key("escape"));
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// A picture the window shows
struct Picture {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
}

impl Drop for Picture {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

struct Window {
    hwnd: HWND,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    alpha: u8,
    takes: Takes,
    /// None: one flat colour, painted by this brush
    picture: Option<Picture>,
    brush: Option<HBRUSH>,
}

impl Window {
    fn make(pane: &Pane) -> Result<Window, String> {
        unsafe {
            let hinstance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
            let class = w!("AfterGlowTools");
            let cross = LoadCursorW(None, IDC_CROSS).unwrap_or_default();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hinstance.into(), lpszClassName: class, hCursor: cross, ..Default::default() });
            let mut ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
            if pane.takes == Takes::Nothing {
                ex |= WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
            }
            let hwnd = CreateWindowExW(ex, class, w!("AfterGlow tools"), WS_POPUP, pane.x, pane.y, pane.w as i32, pane.h as i32, None, None, Some(hinstance.into()), None).map_err(|e| format!("a tool's window couldn't be made: {e}"))?;
            Ok(Window { hwnd, x: pane.x, y: pane.y, w: pane.w, h: pane.h, alpha: pane.alpha, takes: pane.takes, picture: None, brush: None })
        }
    }

    /// Put the pane's look into the window and show it
    fn show(&mut self, pane: &Pane) -> Result<(), String> {
        (self.x, self.y, self.w, self.h, self.alpha) = (pane.x, pane.y, pane.w, pane.h, pane.alpha);
        match &pane.look {
            Look::Fill([r, g, b]) => unsafe {
                let colour = COLORREF(*r as u32 | (*g as u32) << 8 | (*b as u32) << 16);
                let brush = CreateSolidBrush(colour);
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), self.x, self.y, self.w as i32, self.h as i32, SWP_NOACTIVATE);
                let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), self.alpha, LWA_ALPHA);
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                let old = self.brush.replace(brush);
                self.paint();
                if let Some(old) = old {
                    let _ = DeleteObject(old.into());
                }
            },
            Look::Picture(px) => {
                self.picture = None;
                self.picture = Some(picture(px, self.w, self.h)?);
                self.hand();
                unsafe {
                    let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                }
            }
        }
        Ok(())
    }

    /// The flat colour over the whole window
    fn paint(&self) {
        let Some(brush) = self.brush else { return };
        unsafe {
            let dc = GetDC(Some(self.hwnd));
            let all = windows::Win32::Foundation::RECT { left: 0, top: 0, right: self.w as i32, bottom: self.h as i32 };
            FillRect(dc, &all, brush);
            ReleaseDC(Some(self.hwnd), dc);
            let _ = ValidateRect(Some(self.hwnd), None);
        }
    }

    /// Hands the picture (its place, how much of it shows) to the window
    fn hand(&self) {
        let Some(p) = &self.picture else { return };
        unsafe {
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: self.alpha, AlphaFormat: AC_SRC_ALPHA as u8 };
            let at = POINT { x: self.x, y: self.y };
            let size = SIZE { cx: self.w as i32, cy: self.h as i32 };
            let from = POINT { x: 0, y: 0 };
            let _ = UpdateLayeredWindow(self.hwnd, None, Some(&at), Some(&size), Some(p.dc), Some(&from), COLORREF(0), Some(&blend), ULW_ALPHA);
        }
    }

    fn place(&mut self, x: i32, y: i32, w: u32, h: u32) {
        if self.picture.is_some() {
            (self.x, self.y) = (x, y);
            return self.hand();
        }
        let grew = w != self.w || h != self.h;
        (self.x, self.y, self.w, self.h) = (x, y, w, h);
        unsafe {
            let _ = SetWindowPos(self.hwnd, None, x, y, w as i32, h as i32, SWP_NOACTIVATE | SWP_NOZORDER);
        }
        if grew {
            self.paint();
        }
    }

    fn set_alpha(&mut self, alpha: u8) {
        self.alpha = alpha;
        if self.picture.is_some() {
            return self.hand();
        }
        unsafe {
            let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), alpha, LWA_ALPHA);
        }
    }

    /// Can this window show `pane` as it is? (a window can't go from a flat
    /// colour to a picture, nor start or stop taking the mouse)
    fn fits(&self, pane: &Pane) -> bool {
        self.takes == pane.takes && self.picture.is_some() == matches!(pane.look, Look::Picture(_))
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.picture = None;
        unsafe {
            let _ = DestroyWindow(self.hwnd);
            if let Some(b) = self.brush.take() {
                let _ = DeleteObject(b.into());
            }
        }
    }
}

fn picture(px: &[u8], w: u32, h: u32) -> Result<Picture, String> {
    if px.len() != w as usize * h as usize * 4 || px.is_empty() {
        return Err(format!("a tool's picture is {} bytes, not {w} x {h}", px.len()));
    }
    unsafe {
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(b) if !bits.is_null() => b,
            _ => {
                let _ = DeleteDC(dc);
                return Err("a tool's picture couldn't be made".into());
            }
        };
        std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u8, px.len());
        let old = SelectObject(dc, bitmap.into());
        Ok(Picture { dc, bitmap, old })
    }
}

fn run(rx: Receiver<Msg>, bell: &Bell, on_event: OnEvent) {
    let mut windows: HashMap<u32, Window> = HashMap::new();
    loop {
        // the windows' own messages
        unsafe {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        for (hwnd, heard) in HEARD.with(|list| std::mem::take(&mut *list.borrow_mut())) {
            let Some((id, _)) = windows.iter().find(|(_, w)| w.hwnd.0 as isize == hwnd) else { continue };
            on_event(match heard {
                Heard::Click(x, y) => Event::Click(*id, x, y),
                Heard::Cancel => Event::Cancel(*id),
                Heard::Key(k) => Event::Key(*id, k),
            });
        }
        // the app's
        loop {
            match rx.try_recv() {
                Ok(Msg::Put(id, pane)) => {
                    let new = !windows.get(&id).is_some_and(|w| w.fits(&pane));
                    if new {
                        windows.remove(&id);
                        match Window::make(&pane) {
                            Ok(w) => {
                                windows.insert(id, w);
                            }
                            Err(e) => {
                                eprintln!("afterglow: {e}");
                                continue;
                            }
                        }
                    }
                    let Some(w) = windows.get_mut(&id) else { continue };
                    if let Err(e) = w.show(&pane) {
                        eprintln!("afterglow: {e}");
                        windows.remove(&id);
                        continue;
                    }
                    if new && pane.takes == Takes::All {
                        unsafe {
                            let _ = SetForegroundWindow(w.hwnd);
                            let _ = SetFocus(Some(w.hwnd));
                        }
                    }
                }
                Ok(Msg::Place(id, x, y, w, h)) => {
                    if let Some(win) = windows.get_mut(&id) {
                        win.place(x, y, w, h);
                    }
                }
                Ok(Msg::Alpha(id, a)) => {
                    if let Some(w) = windows.get_mut(&id) {
                        w.set_alpha(a);
                    }
                }
                Ok(Msg::Drop(id)) => {
                    windows.remove(&id);
                }
                Ok(Msg::Quit) | Err(TryRecvError::Disconnected) => return,
                Err(TryRecvError::Empty) => break,
            }
        }
        unsafe {
            if MsgWaitForMultipleObjects(Some(&[bell.0]), false, u32::MAX, QS_ALLINPUT) == WAIT_FAILED {
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
        }
    }
}
