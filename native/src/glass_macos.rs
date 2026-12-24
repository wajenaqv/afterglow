//! glass.rs's windows on a Mac: borderless panels above everything, on every
//! Space. A picture is a CGImage on a layer of the panel's view, as the edge
//! strips' is (strips_macos.rs); a flat colour is the window's own background,
//! in the screen's own colour space, so a screen test's red is that screen's
//! purest red.
//!
//! A pane that takes the keyboard is a non-activating panel: it hears keys
//! without making AfterGlow the active app, so the app you were in has them
//! again when the pane goes.
//!
//! No thread of its own: AppKit wants all of this on the main thread, so each
//! call is left there to be done in order (`PANES` lives on that thread).
//!
//! Places arrive in the tools' one space (`unit` in glass.rs), and become
//! AppKit's here: points, y up from the bottom of the main screen.

use super::*;
use crate::strips::{CGImageRelease, Image, image};
use crate::wall::{CAN_JOIN_ALL_SPACES, CGPoint, CGRect, CGSize, FULL_SCREEN_AUXILIARY, IGNORES_CYCLE, STATIONARY, Window, close_windows, on_main_later, primary_height};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
use objc2::{class, msg_send, sel};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// kCGScreenSaverWindowLevel: over the menu bar, the Dock and open menus
const LEVEL: isize = 1000;

pub struct Glass {
    /// false once closed: what's still on its way to the main thread is dropped
    alive: Arc<AtomicBool>,
    on_event: OnEvent,
}

struct Shown {
    window: Window,
    /// None: one flat colour
    layer: Option<Window>,
    takes: Takes,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    alpha: u8,
    on_event: OnEvent,
}

thread_local! {
    /// The panes on screen (the main thread's)
    static PANES: RefCell<HashMap<u32, Shown>> = RefCell::new(HashMap::new());
}

impl Glass {
    /// (no windows yet)
    pub fn open(on_event: OnEvent) -> Result<Glass, String> {
        Ok(Glass { alive: Arc::new(AtomicBool::new(true)), on_event })
    }

    fn later(&self, f: impl FnOnce(&mut HashMap<u32, Shown>) + Send + 'static) {
        let alive = self.alive.clone();
        on_main_later(move || {
            if alive.load(Ordering::SeqCst) {
                PANES.with_borrow_mut(f);
            }
        });
    }

    /// Show a pane, in place of the one with this id
    pub fn put(&self, id: u32, pane: Pane) {
        // (a picture's CGImage is made here, not on the main thread)
        let picture = match &pane.look {
            Look::Fill(_) => None,
            Look::Picture(px) if px.len() == pane.w as usize * pane.h as usize * 4 && !px.is_empty() => match image(px, pane.w as usize, pane.h as usize) {
                Some(i) => Some(i),
                None => return eprintln!("afterglow: a tool's picture couldn't be made"),
            },
            Look::Picture(px) => return eprintln!("afterglow: a tool's picture is {} bytes, not {} x {}", px.len(), pane.w, pane.h),
        };
        let on_event = self.on_event.clone();
        let fill = if let Look::Fill(rgb) = pane.look { Some(rgb) } else { None };
        let pane = Pane { look: Look::Fill(fill.unwrap_or_default()), ..pane };
        self.later(move |panes| {
            // a window can't go from a flat colour to a picture, nor start or stop taking the mouse
            if panes.get(&id).is_some_and(|s| s.takes != pane.takes || s.layer.is_some() != picture.is_some()) {
                panes.remove(&id);
            }
            let new = !panes.contains_key(&id);
            if new {
                match unsafe { make(&pane, picture.is_some(), on_event) } {
                    Ok(s) => {
                        panes.insert(id, s);
                    }
                    Err(e) => return eprintln!("afterglow: {e}"),
                }
            }
            let Some(s) = panes.get_mut(&id) else { return };
            (s.x, s.y, s.w, s.h, s.alpha) = (pane.x, pane.y, pane.w, pane.h, pane.alpha);
            unsafe { s.show(picture, fill, new) };
        });
    }
    /// Move a pane (and stretch it, when it is one flat colour)
    pub fn place(&self, id: u32, x: i32, y: i32, w: u32, h: u32) {
        self.later(move |panes| {
            let Some(s) = panes.get_mut(&id) else { return };
            (s.x, s.y) = (x, y);
            if s.layer.is_none() {
                (s.w, s.h) = (w, h);
            }
            unsafe { s.stand() };
        });
    }
    pub fn alpha(&self, id: u32, alpha: u8) {
        self.later(move |panes| {
            if let Some(s) = panes.get_mut(&id) {
                s.alpha = alpha;
                unsafe { s.fade() };
            }
        });
    }
    pub fn drop_pane(&self, id: u32) {
        self.later(move |panes| {
            panes.remove(&id);
        });
    }
}

impl Drop for Glass {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::SeqCst);
        on_main_later(|| PANES.with_borrow_mut(HashMap::clear));
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        close_windows(vec![Window(self.window.0.clone())]);
    }
}

/// A pane's rectangle in AppKit's points
fn frame(x: i32, y: i32, w: u32, h: u32, unit: f64, primary: f64) -> CGRect {
    let (w, h) = (w as f64 / unit, h as f64 / unit);
    CGRect { origin: CGPoint { x: x as f64 / unit, y: primary - y as f64 / unit - h }, size: CGSize { width: w, height: h } }
}

impl Shown {
    unsafe fn stand(&self) {
        unsafe {
            let r = frame(self.x, self.y, self.w, self.h, unit(), primary_height());
            let _: () = msg_send![&*self.window.0, setFrame: r, display: true];
            self.fade();
        }
    }

    unsafe fn fade(&self) {
        // (nothing of it to see: AppKit keeps an empty window a point large)
        let alpha = if self.w == 0 || self.h == 0 { 0.0 } else { self.alpha as f64 / 255.0 };
        unsafe {
            let _: () = msg_send![&*self.window.0, setAlphaValue: alpha];
        }
    }

    unsafe fn show(&self, picture: Option<Image>, fill: Option<[u8; 3]>, new: bool) {
        unsafe {
            self.stand();
            if let (Some(picture), Some(layer)) = (picture, &self.layer) {
                // straight away, without Core Animation's fade between pictures
                let _: () = msg_send![class!(CATransaction), begin];
                let _: () = msg_send![class!(CATransaction), setDisableActions: true];
                let view: *mut AnyObject = msg_send![&*self.window.0, contentView];
                let bounds: CGRect = msg_send![&*view, bounds];
                let _: () = msg_send![&*layer.0, setFrame: bounds];
                let _: () = msg_send![&*layer.0, setContents: picture.0 as *mut AnyObject];
                let _: () = msg_send![class!(CATransaction), commit];
                CGImageRelease(picture.0); // the layer holds it now
            }
            if new && self.takes == Takes::All {
                let nil: *const AnyObject = std::ptr::null();
                let _: () = msg_send![&*self.window.0, makeKeyAndOrderFront: nil];
                let view: *mut AnyObject = msg_send![&*self.window.0, contentView];
                let _: bool = msg_send![&*self.window.0, makeFirstResponder: view];
            }
            // in front without making AfterGlow the active app
            let _: () = msg_send![&*self.window.0, orderFrontRegardless];
            if let Some(rgb) = fill {
                // (once it's on screen: then it knows which screen's colours are meant)
                let _: () = msg_send![&*self.window.0, setBackgroundColor: colour(&self.window.0, rgb)];
            }
        }
    }
}

/// A colour in the window's screen's own space: sent to the screen as it is
unsafe fn colour(window: &AnyObject, rgb: [u8; 3]) -> *mut AnyObject {
    let [r, g, b] = rgb.map(|c| c as f64 / 255.0);
    unsafe {
        let screen: *mut AnyObject = msg_send![window, screen];
        if !screen.is_null() {
            let space: *mut AnyObject = msg_send![&*screen, colorSpace];
            // NSColorSpaceModelRGB: 1
            let model: isize = if space.is_null() { -1 } else { msg_send![&*space, colorSpaceModel] };
            if model == 1 {
                let parts = [r, g, b, 1.0];
                return msg_send![class!(NSColor), colorWithColorSpace: space, components: parts.as_ptr(), count: 4isize];
            }
        }
        msg_send![class!(NSColor), colorWithSRGBRed: r, green: g, blue: b, alpha: 1.0f64]
    }
}

/// Make a pane's window, not on screen yet. Main thread.
unsafe fn make(pane: &Pane, picture: bool, on_event: OnEvent) -> Result<Shown, String> {
    const NON_ACTIVATING_PANEL: usize = 1 << 7; // NSWindowStyleMaskNonactivatingPanel (borderless: 0)
    let failed = || "a tool's window couldn't be made".to_string();
    unsafe {
        let frame = frame(pane.x, pane.y, pane.w, pane.h, unit(), primary_height());
        let alloc: Allocated<AnyObject> = msg_send![panel_class(), alloc];
        let window: Option<Retained<AnyObject>> = msg_send![alloc, initWithContentRect: frame, styleMask: NON_ACTIVATING_PANEL, backing: 2usize, defer: false];
        let window = window.ok_or_else(failed)?;
        let _: () = msg_send![&*window, setReleasedWhenClosed: false];
        let _: () = msg_send![&*window, setCanHide: false]; // Cmd+H in Settings hides that window, never this one
        let _: () = msg_send![&*window, setHidesOnDeactivate: false]; // (a panel's default is to)
        let _: () = msg_send![&*window, setLevel: LEVEL];
        let _: () = msg_send![&*window, setCollectionBehavior: CAN_JOIN_ALL_SPACES | STATIONARY | IGNORES_CYCLE | FULL_SCREEN_AUXILIARY];
        let _: () = msg_send![&*window, setIgnoresMouseEvents: pane.takes == Takes::Nothing];
        let _: () = msg_send![&*window, setHasShadow: false];
        let _: () = msg_send![&*window, setOpaque: false];
        let clear: *mut AnyObject = msg_send![class!(NSColor), clearColor];
        let _: () = msg_send![&*window, setBackgroundColor: clear];
        let _: () = msg_send![&*window, setAnimationBehavior: 2isize]; // NSWindowAnimationBehaviorNone
        let _: () = msg_send![&*window, setAlphaValue: 0.0f64];

        let bounds = CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: frame.size };
        let alloc: Allocated<AnyObject> = msg_send![view_class(), alloc];
        let view: Option<Retained<AnyObject>> = msg_send![alloc, initWithFrame: bounds];
        let view = view.ok_or_else(failed)?;
        let _: () = msg_send![&*window, setContentView: &*view];
        let layer = if picture {
            let _: () = msg_send![&*view, setWantsLayer: true];
            let backing: *mut AnyObject = msg_send![&*view, layer];
            // (a layer of our own inside the view's: see strips_macos.rs)
            let layer: *mut AnyObject = msg_send![class!(CALayer), layer];
            let (false, Some(layer)) = (backing.is_null(), Retained::retain(layer)) else { return Err(failed()) };
            let _: () = msg_send![&*layer, setContentsScale: unit()];
            let _: () = msg_send![&*backing, addSublayer: &*layer];
            Some(Window(layer))
        } else {
            None
        };
        Ok(Shown { window: Window(window), layer, takes: pane.takes, x: pane.x, y: pane.y, w: pane.w, h: pane.h, alpha: pane.alpha, on_event })
    }
}

// ---- clicks and keys ----

/// Tell the app what happened on the pane whose window this is
fn tell(window: *mut AnyObject, what: impl FnOnce(u32, &Shown) -> Event) {
    let told = PANES.with_borrow(|panes| panes.iter().find(|(_, s)| std::ptr::eq(&*s.window.0, window)).map(|(id, s)| (what(*id, s), s.on_event.clone())));
    if let Some((event, on_event)) = told {
        on_event(event);
    }
}

/// A key's name for the tools, by its code on every Mac keyboard
fn key_name(code: u16) -> Option<&'static str> {
    Some(match code {
        49 => "space",
        124 => "right",
        123 => "left",
        36 | 76 => "enter",
        53 => "escape",
        _ => return None,
    })
}

/// A borderless panel that can have the keyboard (AppKit's own can't)
fn panel_class() -> &'static AnyClass {
    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    extern "C-unwind" fn yes(_this: *mut AnyObject, _: Sel) -> Bool {
        Bool::YES
    }
    CLASS.get_or_init(|| {
        let mut made = ClassBuilder::new(c"AfterGlowToolsPanel", class!(NSPanel)).expect("one class of this name");
        unsafe { made.add_method(sel!(canBecomeKeyWindow), yes as extern "C-unwind" fn(_, _) -> _) };
        made.register()
    })
}

fn view_class() -> &'static AnyClass {
    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    unsafe fn window_of(view: *mut AnyObject) -> *mut AnyObject {
        unsafe { msg_send![&*view, window] }
    }
    extern "C-unwind" fn mouse_down(this: *mut AnyObject, _: Sel, event: *mut AnyObject) {
        if event.is_null() {
            return;
        }
        // points, y up from the window's bottom
        let at: CGPoint = unsafe { msg_send![&*event, locationInWindow] };
        let u = unit();
        tell(unsafe { window_of(this) }, |id, s| Event::Click(id, (at.x * u) as i32, (s.h as f64 - at.y * u) as i32));
    }
    extern "C-unwind" fn right_down(this: *mut AnyObject, _: Sel, _event: *mut AnyObject) {
        tell(unsafe { window_of(this) }, |id, _| Event::Cancel(id));
    }
    // (other keys do nothing, and don't beep)
    extern "C-unwind" fn key_down(this: *mut AnyObject, _: Sel, event: *mut AnyObject) {
        if event.is_null() {
            return;
        }
        let code: u16 = unsafe { msg_send![&*event, keyCode] };
        if let Some(name) = key_name(code) {
            tell(unsafe { window_of(this) }, |id, _| Event::Key(id, name));
        }
    }
    extern "C-unwind" fn yes(_this: *mut AnyObject, _: Sel) -> Bool {
        Bool::YES
    }
    extern "C-unwind" fn first_mouse(_this: *mut AnyObject, _: Sel, _event: *mut AnyObject) -> Bool {
        Bool::YES
    }
    CLASS.get_or_init(|| {
        let mut made = ClassBuilder::new(c"AfterGlowToolsView", class!(NSView)).expect("one class of this name");
        unsafe {
            made.add_method(sel!(mouseDown:), mouse_down as extern "C-unwind" fn(_, _, _));
            made.add_method(sel!(rightMouseDown:), right_down as extern "C-unwind" fn(_, _, _));
            made.add_method(sel!(keyDown:), key_down as extern "C-unwind" fn(_, _, _));
            made.add_method(sel!(acceptsFirstResponder), yes as extern "C-unwind" fn(_, _) -> _);
            made.add_method(sel!(acceptsFirstMouse:), first_mouse as extern "C-unwind" fn(_, _, _) -> _);
        }
        made.register()
    })
}

// ---- a check on a real Mac (the test program's --glass-check) ----

/// Puts panes up, looks at the windows that came of them, clicks and types on
/// one, and takes them down. Ok: what was seen. Not on the main thread.
pub fn check() -> Result<String, String> {
    use crate::wall::on_main;
    use std::sync::Mutex;
    use std::time::Duration;
    let heard: Arc<Mutex<Vec<Event>>> = Arc::default();
    let h = heard.clone();
    set_unit(2.0);
    let g = Glass::open(Arc::new(move |e| h.lock().unwrap().push(e)))?;
    let wait = || std::thread::sleep(Duration::from_millis(400));
    g.put(1, Pane { x: 200, y: 100, w: 600, h: 400, alpha: 128, look: Look::Fill([255, 0, 0]), takes: Takes::All });
    g.put(2, Pane { x: 400, y: 200, w: 60, h: 40, alpha: 255, look: Look::Picture([0, 255, 0, 255].repeat(60 * 40)), takes: Takes::Nothing });
    wait();
    // each window: its frame in points from the main screen's top left, whether
    // it's on screen, how much of it shows, whether it has the keyboard
    type Seen = (f64, f64, f64, f64, bool, f64, bool, bool);
    let look = |id: u32| -> Option<Seen> {
        on_main(move || {
            PANES.with_borrow(|panes| {
                let s = panes.get(&id)?;
                unsafe {
                    let w = &*s.window.0;
                    let f: CGRect = msg_send![w, frame];
                    let top = primary_height() - f.origin.y - f.size.height;
                    Some((f.origin.x, top, f.size.width, f.size.height, msg_send![w, isVisible], msg_send![w, alphaValue], msg_send![w, isKeyWindow], msg_send![w, ignoresMouseEvents]))
                }
            })
        })
        .flatten()
    };
    let (fill, picture) = (look(1).ok_or("the colour's window isn't there")?, look(2).ok_or("the picture's window isn't there")?);
    let near = |a: f64, b: f64| (a - b).abs() < 0.6;
    let stands = |s: &Seen, want: [f64; 4]| near(s.0, want[0]) && near(s.1, want[1]) && near(s.2, want[2]) && near(s.3, want[3]) && s.4;
    if !stands(&fill, [100.0, 50.0, 300.0, 200.0]) || (fill.5 - 128.0 / 255.0).abs() > 0.01 || fill.7 {
        return Err(format!("the colour: {fill:?}"));
    }
    if !stands(&picture, [200.0, 100.0, 30.0, 20.0]) || !picture.7 {
        return Err(format!("the picture: {picture:?}"));
    }
    // a click 20 points right and 10 down, a right click, space, Esc and a key nobody wants
    on_main(|| {
        let window = PANES.with_borrow(|p| p.get(&1).map(|s| s.window.0.clone()));
        let Some(window) = window else { return };
        unsafe {
            let number: isize = msg_send![&*window, windowNumber];
            let nil: *mut AnyObject = std::ptr::null_mut();
            for kind in [1usize, 3] {
                let e: *mut AnyObject = msg_send![class!(NSEvent), mouseEventWithType: kind, location: CGPoint { x: 20.0, y: 190.0 }, modifierFlags: 0usize, timestamp: 0.0f64, windowNumber: number, context: nil, eventNumber: 0isize, clickCount: 1isize, pressure: 1.0f32];
                let _: () = msg_send![&*window, sendEvent: e];
            }
            let text: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: c" ".as_ptr()];
            for code in [49u16, 53, 0] {
                let e: *mut AnyObject = msg_send![class!(NSEvent), keyEventWithType: 10usize, location: CGPoint { x: 0.0, y: 0.0 }, modifierFlags: 0usize, timestamp: 0.0f64, windowNumber: number, context: nil, characters: text, charactersIgnoringModifiers: text, isARepeat: false, keyCode: code];
                let _: () = msg_send![&*window, sendEvent: e];
            }
        }
    });
    let got = heard.lock().unwrap().clone();
    let want = [Event::Click(1, 40, 20), Event::Cancel(1), Event::Key(1, "space"), Event::Key(1, "escape")];
    if got != want {
        return Err(format!("heard {got:?}, not {want:?}"));
    }
    g.place(1, 0, 0, 200, 0);
    g.place(2, 600, 300, 0, 0);
    wait();
    let (empty, moved) = (look(1).ok_or("gone")?, look(2).ok_or("gone")?);
    if empty.5 != 0.0 || !stands(&moved, [300.0, 150.0, 30.0, 20.0]) {
        return Err(format!("after moving: {empty:?} {moved:?}"));
    }
    drop(g);
    wait();
    if on_main(|| PANES.with_borrow(|p| p.len())) != Some(0) {
        return Err("panes left after closing".into());
    }
    Ok(format!("keyboard {}, colour {fill:?}, picture {picture:?}", fill.6))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panes_place_in_appkits_points() {
        // 2 units a point; the main screen is 900 points high
        let r = frame(200, 100, 600, 400, 2.0, 900.0);
        assert_eq!((r.origin.x, r.origin.y, r.size.width, r.size.height), (100.0, 650.0, 300.0, 200.0));
        // a screen above the main one has negative y
        assert_eq!(frame(0, -400, 200, 400, 2.0, 900.0).origin.y, 900.0);
    }

    #[test]
    fn keys_have_the_names_the_tools_know() {
        assert_eq!([49, 124, 123, 36, 76, 53].map(|c| key_name(c).unwrap()), ["space", "right", "left", "enter", "enter", "escape"]);
        assert_eq!(key_name(0), None);
    }
}
