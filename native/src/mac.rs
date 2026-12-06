//! What the wallpapers ask of macOS outside the walls themselves (those are
//! wall_macos.rs): text in the system's font by Core Text, and the local time
//! with the user's 12/24-hour setting and time zone for the clocks. Windows
//! does the same with GDI and its own calls (sysfont.rs, overlay/draw.rs,
//! scenes/clocktime.rs).
//!
//! Plain C calls into CoreFoundation, CoreGraphics and Core Text; the one
//! Objective-C call is NSFont's system font at a weight (an NSFont is a
//! CTFont, so Core Text takes it as it is).

use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use std::ffi::{c_char, c_void};

type CFTypeRef = *const c_void;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithBytes(alloc: CFTypeRef, bytes: *const u8, len: isize, encoding: u32, external: bool) -> CFTypeRef;
    fn CFStringGetCString(s: CFTypeRef, buffer: *mut c_char, size: isize, encoding: u32) -> bool;
    fn CFDictionaryCreate(alloc: CFTypeRef, keys: *const CFTypeRef, values: *const CFTypeRef, n: isize, key_callbacks: *const c_void, value_callbacks: *const c_void) -> CFTypeRef;
    fn CFAttributedStringCreate(alloc: CFTypeRef, s: CFTypeRef, attributes: CFTypeRef) -> CFTypeRef;
    fn CFLocaleCopyCurrent() -> CFTypeRef;
    fn CFDateFormatterCreate(alloc: CFTypeRef, locale: CFTypeRef, date_style: isize, time_style: isize) -> CFTypeRef;
    fn CFDateFormatterGetFormat(formatter: CFTypeRef) -> CFTypeRef;
    fn CFTimeZoneCopyDefault() -> CFTypeRef;
    fn CFTimeZoneGetName(zone: CFTypeRef) -> CFTypeRef;
    fn CFRelease(cf: CFTypeRef);
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    static kCFBooleanTrue: CFTypeRef;
}

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    static kCTFontAttributeName: CFTypeRef;
    static kCTForegroundColorFromContextAttributeName: CFTypeRef;
    fn CTLineCreateWithAttributedString(s: CFTypeRef) -> CFTypeRef;
    fn CTLineGetTypographicBounds(line: CFTypeRef, ascent: *mut f64, descent: *mut f64, leading: *mut f64) -> f64;
    fn CTLineDraw(line: CFTypeRef, context: CFTypeRef);
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGColorSpaceCreateDeviceGray() -> CFTypeRef;
    fn CGBitmapContextCreate(data: *mut c_void, w: usize, h: usize, bits: usize, row: usize, space: CFTypeRef, info: u32) -> CFTypeRef;
    fn CGContextSetGrayFillColor(context: CFTypeRef, gray: f64, alpha: f64);
    fn CGContextSetTextPosition(context: CFTypeRef, x: f64, y: f64);
    fn CGColorSpaceRelease(space: CFTypeRef);
    fn CGContextRelease(context: CFTypeRef);
}

// AppKit has NSFont
#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

const UTF8: u32 = 0x0800_0100; // kCFStringEncodingUTF8

/// A CoreFoundation string of ours (released when dropped)
struct CfString(CFTypeRef);
impl CfString {
    fn new(s: &str) -> CfString {
        CfString(unsafe { CFStringCreateWithBytes(std::ptr::null(), s.as_ptr(), s.len() as isize, UTF8, false) })
    }
}
impl Drop for CfString {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

/// A CoreFoundation string we don't own, as a Rust String
unsafe fn rust_string(s: CFTypeRef) -> Option<String> {
    if s.is_null() {
        return None;
    }
    let mut buffer = [0 as c_char; 256];
    unsafe {
        if !CFStringGetCString(s, buffer.as_mut_ptr(), buffer.len() as isize, UTF8) {
            return None;
        }
        Some(std::ffi::CStr::from_ptr(buffer.as_ptr()).to_string_lossy().into_owned())
    }
}

// ---- text ----

/// A line of text in the system font (SF Pro, what the web clocks get on a
/// Mac from `"SF Pro Display", system-ui`), set by Core Text, which also
/// finds another font for any character SF lacks (other scripts, symbols).
/// Released when dropped.
struct Line(CFTypeRef);

impl Line {
    /// `weight` as in CSS: 400 regular, 600 semibold, 700 bold. `px`: the font's size
    fn new(text: &str, weight: i32, px: f32) -> Option<Line> {
        // NSFontWeight: regular 0, medium 0.23, semibold 0.3, bold 0.4
        let w: f64 = match weight {
            ..=450 => 0.0,
            451..=550 => 0.23,
            551..=650 => 0.3,
            _ => 0.4,
        };
        // NSFont hands back an object that only lives until the end of this pool
        autoreleasepool(|_| unsafe {
            let font: Option<Retained<AnyObject>> = msg_send![class!(NSFont), systemFontOfSize: px.max(1.0) as f64, weight: w];
            let font = font?;
            let s = CfString::new(text);
            if s.0.is_null() {
                return None;
            }
            // the font, and the colour from the picture it's drawn into (white)
            let keys = [kCTFontAttributeName, kCTForegroundColorFromContextAttributeName];
            let values = [Retained::as_ptr(&font) as CFTypeRef, kCFBooleanTrue];
            let attributes = CFDictionaryCreate(std::ptr::null(), keys.as_ptr(), values.as_ptr(), 2, &raw const kCFTypeDictionaryKeyCallBacks, &raw const kCFTypeDictionaryValueCallBacks);
            if attributes.is_null() {
                return None;
            }
            let attributed = CFAttributedStringCreate(std::ptr::null(), s.0, attributes);
            CFRelease(attributes);
            if attributed.is_null() {
                return None;
            }
            let line = CTLineCreateWithAttributedString(attributed);
            CFRelease(attributed);
            (!line.is_null()).then_some(Line(line))
        })
    }

    /// How far the pen moves over the whole line, px
    fn width(&self) -> f32 {
        unsafe { CTLineGetTypographicBounds(self.0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) as f32 }
    }

    /// How much of each pixel the letters cover (0..255), in a picture w by h,
    /// the pen starting at `x` with the baseline `base` px from the top
    fn draw(&self, x: f32, base: f32, w: usize, h: usize) -> Vec<u8> {
        let mut cover = vec![0u8; w * h];
        if w == 0 || h == 0 {
            return cover;
        }
        unsafe {
            let gray = CGColorSpaceCreateDeviceGray();
            // 8 bits a pixel, no alpha (kCGImageAlphaNone): the grey is the cover
            let context = CGBitmapContextCreate(cover.as_mut_ptr() as *mut c_void, w, h, 8, w, gray, 0);
            CGColorSpaceRelease(gray);
            if context.is_null() {
                return cover;
            }
            CGContextSetGrayFillColor(context, 1.0, 1.0);
            // CoreGraphics measures y up from the bottom; the picture's first row is its top
            CGContextSetTextPosition(context, x as f64, h as f64 - base as f64);
            CTLineDraw(self.0, context);
            CGContextRelease(context);
        }
        cover
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) };
    }
}

/// How wide `text` is in the system font of this weight at `px`
pub fn text_width(text: &str, weight: i32, px: f32) -> f32 {
    Line::new(text, weight, px).map_or(0.0, |l| l.width())
}

/// `text` in the system font of this weight at `px`, the pen starting at `x`,
/// the baseline `base` px from the top of a picture w by h: how much of each
/// pixel it covers (0..255), and how far the pen moved
pub fn draw_text(text: &str, weight: i32, px: f32, x: f32, base: f32, w: usize, h: usize) -> (Vec<u8>, f32) {
    match Line::new(text, weight, px) {
        Some(line) => (line.draw(x, base, w, h), line.width()),
        None => (vec![0; w * h], 0.0),
    }
}

// ---- the clock ----

/// The time here and now: (year, month 1-12, day, weekday 0 = Sunday, hour, minute, second, ms)
pub fn local_time() -> (u32, u32, u32, u32, u32, u32, u32, u32) {
    // <time.h>'s struct tm, as macOS lays it out
    #[repr(C)]
    struct Tm {
        sec: i32,
        min: i32,
        hour: i32,
        mday: i32,
        mon: i32,
        year: i32,
        wday: i32,
        yday: i32,
        isdst: i32,
        gmtoff: i64,
        zone: *const c_char,
    }
    unsafe extern "C" {
        fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm;
    }
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let secs = since.as_secs() as i64;
    let mut tm = Tm { sec: 0, min: 0, hour: 0, mday: 1, mon: 0, year: 70, wday: 4, yday: 0, isdst: 0, gmtoff: 0, zone: std::ptr::null() };
    unsafe { localtime_r(&secs, &mut tm) };
    (
        (tm.year + 1900) as u32,
        (tm.mon + 1) as u32,
        tm.mday as u32,
        tm.wday as u32,
        tm.hour as u32,
        tm.min as u32,
        tm.sec as u32,
        since.subsec_millis(),
    )
}

/// Does this Mac show the time with AM / PM? (System Settings → General →
/// Date & Time → 24-hour time, which the short time format follows)
pub fn twelve_hours() -> bool {
    unsafe {
        let locale = CFLocaleCopyCurrent();
        // no date, the short time: "h:mm a" or "HH:mm"
        let formatter = CFDateFormatterCreate(std::ptr::null(), locale, 0, 1);
        let format = if formatter.is_null() { None } else { rust_string(CFDateFormatterGetFormat(formatter)) };
        if !formatter.is_null() {
            CFRelease(formatter);
        }
        if !locale.is_null() {
            CFRelease(locale);
        }
        format.is_some_and(|f| is_twelve(&f))
    }
}

/// A time format (Unicode's patterns) counts hours to 12: h or K, or an AM / PM (a)
fn is_twelve(format: &str) -> bool {
    // text in quotes is shown as it is, not a pattern
    let mut quoted = false;
    for c in format.chars() {
        match c {
            '\'' => quoted = !quoted,
            'h' | 'K' | 'a' if !quoted => return true,
            _ => {}
        }
    }
    false
}

/// The time zone's name ("Europe/Amsterdam"), or ""
pub fn time_zone() -> String {
    unsafe {
        let zone = CFTimeZoneCopyDefault();
        if zone.is_null() {
            return String::new();
        }
        let name = rust_string(CFTimeZoneGetName(zone)).unwrap_or_default();
        CFRelease(zone);
        name
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn twelve_or_twenty_four() {
        assert!(super::is_twelve("h:mm a"));
        assert!(super::is_twelve("K:mm"));
        assert!(!super::is_twelve("HH:mm"));
        assert!(!super::is_twelve("H 'h' mm")); // French: "14 h 05"
    }

    /// Core Text draws without a screen (CI's Mac has none): characters from
    /// other scripts come out covered, white on black, inside the box
    #[test]
    fn core_text_draws() {
        for c in ["中", "✓", "é", "ع"] {
            let (cover, advance) = super::draw_text(c, 400, 32.0, 1.0, 40.0, 48, 64);
            assert_eq!(cover.len(), 48 * 64);
            let lit = cover.iter().filter(|&&v| v > 0).count();
            assert!(lit > 0 && advance > 0.0, "{c} wasn't drawn: advance {advance}, {lit} lit");
            // nothing below the baseline's room for these (40 px down, 64 high)
            assert!(cover[63 * 48..].iter().all(|&v| v == 0), "{c} reaches the bottom row");
        }
        // heavier weights are no narrower; nothing is empty
        let widths: Vec<f32> = [400, 600, 700].iter().map(|&w| super::text_width("3:34", w, 100.0)).collect();
        assert!(widths[0] > 100.0 && widths[0] <= widths[1] && widths[1] <= widths[2], "{widths:?}");
        assert_eq!(super::text_width("", 400, 100.0), 0.0);
    }

    #[test]
    fn local_time_is_sane() {
        let (year, month, day, weekday, hour, minute, second, ms) = super::local_time();
        assert!(year >= 2026 && (1..=12).contains(&month) && (1..=31).contains(&day) && weekday < 7);
        assert!(hour < 24 && minute < 60 && second < 61 && ms < 1000);
        assert!(!super::time_zone().is_empty());
    }

    /// This Mac's values: `cargo test --lib live_mac_text -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_mac_text() {
        println!("local time: {:?}", super::local_time());
        println!("12 hours: {}  time zone: {:?}", super::twelve_hours(), super::time_zone());
        for weight in [400, 600, 700] {
            println!("width of 3:34 at 100 px, weight {weight}: {}", super::text_width("3:34", weight, 100.0));
        }
        for c in ["中", "✓", "é"] {
            let (cover, advance) = super::draw_text(c, 400, 32.0, 1.0, 40.0, 48, 64);
            println!("{c}: advance {advance:.1}, {} pixels covered", cover.iter().filter(|&&v| v > 0).count());
        }
    }
}
