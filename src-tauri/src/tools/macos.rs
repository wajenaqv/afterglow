// What the tools ask of macOS itself: the screens' arrangement (align.rs),
// its colour picker and the clipboard (colour.rs), and what's held down
// (find.rs, sound.rs). All of it public; the monitors' own settings are in
// ddc_macos.rs and sound in sound_macos.rs.

use std::ffi::{CStr, CString, c_char, c_void};

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};

pub type Ref = *const c_void;
pub const UTF8: u32 = 0x0800_0100;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub fn CFRelease(object: Ref);
    pub fn CFStringCreateWithCString(allocator: Ref, text: *const c_char, encoding: u32) -> Ref;
    fn CFStringGetCString(string: Ref, buffer: *mut c_char, size: isize, encoding: u32) -> bool;
    fn CFUUIDCreateString(allocator: Ref, uuid: Ref) -> Ref;
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[link(name = "CoreGraphics", kind = "framework")]
#[allow(clashing_extern_declarations)] // (platform/macos.rs has the same rectangle in two halves)
unsafe extern "C" {
    fn CGGetActiveDisplayList(max: u32, displays: *mut u32, count: *mut u32) -> i32;
    fn CGDisplayBounds(display: u32) -> Rect;
    fn CGBeginDisplayConfiguration(config: *mut *mut c_void) -> i32;
    fn CGConfigureDisplayOrigin(config: *mut c_void, display: u32, x: i32, y: i32) -> i32;
    fn CGCompleteDisplayConfiguration(config: *mut c_void, how_long: u32) -> i32;
    fn CGCancelDisplayConfiguration(config: *mut c_void) -> i32;
    fn CGEventSourceFlagsState(state: i32) -> u64;
    fn CGEventSourceSecondsSinceLastEventType(state: i32, event_type: u32) -> f64;
}
#[link(name = "ColorSync", kind = "framework")]
unsafe extern "C" {
    fn CGDisplayCreateUUIDFromDisplayID(display: u32) -> Ref;
}

/// A CFString's text; the string is let go of
pub fn text_of(string: Ref) -> Option<String> {
    if string.is_null() {
        return None;
    }
    let mut buffer = [0 as c_char; 512];
    unsafe {
        let ok = CFStringGetCString(string, buffer.as_mut_ptr(), buffer.len() as isize, UTF8);
        CFRelease(string);
        ok.then(|| CStr::from_ptr(buffer.as_ptr()).to_string_lossy().into_owned())
    }
}

// ---- the screens' arrangement ----

/// Every screen showing a desktop (mirrored ones once): its id, and where it is, points
pub fn displays() -> Vec<(u32, Rect)> {
    let (mut ids, mut n) = ([0u32; 32], 0);
    unsafe {
        if CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut n) != 0 {
            return vec![];
        }
        ids[..n as usize].iter().map(|id| (*id, CGDisplayBounds(*id))).collect()
    }
}

/// A name for a screen that stays the same when it's plugged in again
pub fn uuid(display: u32) -> String {
    unsafe {
        let uuid = CGDisplayCreateUUIDFromDisplayID(display);
        if uuid.is_null() {
            return display.to_string();
        }
        let text = text_of(CFUUIDCreateString(std::ptr::null(), uuid));
        CFRelease(uuid);
        text.unwrap_or_else(|| display.to_string())
    }
}

/// Each screen's name and place, points: what System Settings → Displays → Arrange has
pub fn layout() -> Vec<(String, i32, i32)> {
    displays().into_iter().map(|(id, r)| (uuid(id), r.x.round() as i32, r.y.round() as i32)).collect()
}

/// Put the screens there, for good, all at once
pub fn place(want: &[(String, i32, i32)]) -> Result<(), String> {
    const PERMANENTLY: u32 = 2; // kCGConfigurePermanently
    let moves: Vec<(u32, i32, i32)> = displays()
        .into_iter()
        .filter_map(|(id, r)| {
            let (_, x, y) = want.iter().find(|w| w.0 == uuid(id))?;
            ((r.x.round() as i32, r.y.round() as i32) != (*x, *y)).then_some((id, *x, *y))
        })
        .collect();
    if moves.is_empty() {
        return Ok(());
    }
    let refused = |e: i32| format!("macOS didn't take the arrangement ({e})");
    unsafe {
        let mut config = std::ptr::null_mut();
        match CGBeginDisplayConfiguration(&mut config) {
            0 => {}
            e => return Err(refused(e)),
        }
        for (id, x, y) in moves {
            let e = CGConfigureDisplayOrigin(config, id, x, y);
            if e != 0 {
                CGCancelDisplayConfiguration(config);
                return Err(refused(e));
            }
        }
        match CGCompleteDisplayConfiguration(config, PERMANENTLY) {
            0 => Ok(()),
            e => Err(refused(e)),
        }
    }
}

// ---- what's held down (none of it needs a permission: no key is named) ----

const SHIFT: u64 = 0x2_0000;
const CONTROL: u64 = 0x4_0000;
const OPTION: u64 = 0x8_0000;
const COMMAND: u64 = 0x10_0000;

pub fn modifier_held() -> bool {
    unsafe { CGEventSourceFlagsState(0) & (SHIFT | CONTROL | OPTION | COMMAND) != 0 }
}

/// Is a key besides Ctrl down, or was one pressed just now?
pub fn other_key_down() -> bool {
    const KEY_DOWN: u32 = 10; // (Ctrl and its kind are another sort of event)
    unsafe { CGEventSourceFlagsState(0) & (SHIFT | OPTION | COMMAND) != 0 || CGEventSourceSecondsSinceLastEventType(0, KEY_DOWN) < 0.08 }
}

// ---- colours ----

/// macOS' own colour picker: its magnifier follows the cursor until a click
/// (the colour, sRGB) or Esc (None). It needs no permission to record the
/// screen, which a picture of our own would. On the main thread.
pub fn sample_colour(then: impl Fn(Option<[u8; 3]>) + 'static) {
    unsafe {
        let sampler: Option<Retained<AnyObject>> = msg_send![class!(NSColorSampler), new];
        let Some(sampler) = sampler else { return then(None) };
        // (held on to until it answers)
        let held = std::cell::RefCell::new(Some(sampler.clone()));
        let answer = block2::RcBlock::new(move |colour: *mut AnyObject| {
            then(srgb(colour));
            held.borrow_mut().take();
        });
        let _: () = msg_send![&*sampler, showSamplerWithSelectionHandler: &*answer];
    }
}

unsafe fn srgb(colour: *mut AnyObject) -> Option<[u8; 3]> {
    if colour.is_null() {
        return None;
    }
    unsafe {
        let space: *mut AnyObject = msg_send![class!(NSColorSpace), sRGBColorSpace];
        let c: *mut AnyObject = msg_send![&*colour, colorUsingColorSpace: space];
        if c.is_null() {
            return None;
        }
        let parts: [f64; 3] = [msg_send![&*c, redComponent], msg_send![&*c, greenComponent], msg_send![&*c, blueComponent]];
        Some(parts.map(|p| (p.clamp(0.0, 1.0) * 255.0).round() as u8))
    }
}

/// Onto the clipboard
pub fn copy(text: &str) {
    let Ok(text) = CString::new(text) else { return };
    unsafe {
        let string = |s: &CStr| -> *mut AnyObject { msg_send![class!(NSString), stringWithUTF8String: s.as_ptr()] };
        let board: *mut AnyObject = msg_send![class!(NSPasteboard), generalPasteboard];
        if board.is_null() {
            return;
        }
        let _: isize = msg_send![&*board, clearContents];
        let _: bool = msg_send![&*board, setString: string(&text), forType: string(c"public.utf8-plain-text")];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrangement_is_read_and_left_as_it_is() {
        let now = layout();
        // (a build machine may have no screen)
        assert!(now.is_empty() || now.iter().any(|d| (d.1, d.2) == (0, 0)), "{now:?}");
        assert!(place(&now).is_ok());
        assert_eq!(layout(), now);
    }

    #[test]
    fn a_colour_comes_back_as_it_went() {
        let sent = [51u8, 255, 153];
        let back = unsafe {
            let [r, g, b] = sent.map(|c| c as f64 / 255.0);
            srgb(msg_send![class!(NSColor), colorWithSRGBRed: r, green: g, blue: b, alpha: 1.0f64])
        };
        assert_eq!(back, Some(sent));
    }

    #[test]
    fn asking_whats_held_is_harmless() {
        let _ = (modifier_held(), other_key_down());
    }
}
