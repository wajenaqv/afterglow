// Talking to monitors on a Mac. macOS has no public way to do it, so this
// uses what every such app does (the ways were read from m1ddc and
// MonitorControl, both MIT; the code is ours):
//
//   - an external monitor on Apple silicon: DDC/CI messages over the cable's
//     I2C line, through IOKit's IOAVService. Which line belongs to which
//     screen is found by its place in the registry (`line_of`). Some ports
//     and adapters don't carry the messages (the HDMI port of the first M1
//     Macs, many USB hubs); then the monitor doesn't answer and has only the veil.
//   - the built-in screen: its brightness, through DisplayServices.
//   - an external monitor on an Intel Mac: not done, only the veil.
//
// Every function that isn't public is looked up by name when it's needed: one
// a later macOS drops means "doesn't answer", not an app that won't start.
//
// Nothing here is ever written unasked, and only the few codes in SETTABLE.

use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::null;
use std::sync::Mutex;
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::macos::{self, CFRelease, CFStringCreateWithCString, Ref, UTF8, text_of};
use super::vcp::{BRIGHTNESS, Found, INPUT, SETTABLE, Value};

/// The least time between two messages to one monitor
const GAP: Duration = Duration::from_millis(50);
/// The built-in screen's light goes out altogether at 0: its lowest here, percent
const LOWEST: u32 = 2;

#[repr(C)]
struct Size {
    w: f64,
    h: f64,
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGDisplayIsBuiltin(display: u32) -> u32;
    fn CGDisplayVendorNumber(display: u32) -> u32;
    fn CGDisplayModelNumber(display: u32) -> u32;
    fn CGDisplayScreenSize(display: u32) -> Size;
    fn CGDisplayCopyDisplayMode(display: u32) -> Ref;
    fn CGDisplayModeGetPixelWidth(mode: Ref) -> usize;
    fn CGDisplayModeGetPixelHeight(mode: Ref) -> usize;
    fn CGDisplayModeRelease(mode: Ref);
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFDictionaryGetValue(dictionary: Ref, key: Ref) -> Ref;
    fn CFRetain(object: Ref) -> Ref;
    fn CFGetTypeID(object: Ref) -> usize;
    fn CFStringGetTypeID() -> usize;
}
#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IORegistryGetRootEntry(port: u32) -> u32;
    fn IORegistryEntryCreateIterator(entry: u32, plane: *const c_char, options: u32, iterator: *mut u32) -> i32;
    fn IOIteratorNext(iterator: u32) -> u32;
    fn IOObjectRelease(object: u32) -> i32;
    fn IORegistryEntryGetName(entry: u32, name: *mut c_char) -> i32;
    fn IORegistryEntryGetPath(entry: u32, plane: *const c_char, path: *mut c_char) -> i32;
    fn IORegistryEntrySearchCFProperty(entry: u32, plane: *const c_char, key: Ref, allocator: Ref, options: u32) -> Ref;
}
unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
}

/// A function of a framework, by name
fn function(framework: &str, name: &CStr) -> Option<*mut c_void> {
    let path = CString::new(framework).ok()?;
    unsafe {
        let library = dlopen(path.as_ptr(), 1); // RTLD_LAZY
        if library.is_null() {
            return None;
        }
        let f = dlsym(library, name.as_ptr());
        (!f.is_null()).then_some(f)
    }
}
const DISPLAY_SERVICES: &str = "/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices";
const CORE_DISPLAY: &str = "/System/Library/Frameworks/CoreDisplay.framework/CoreDisplay";
const IO_KIT: &str = "/System/Library/Frameworks/IOKit.framework/IOKit";

fn string(text: &CStr) -> Ref {
    unsafe { CFStringCreateWithCString(null(), text.as_ptr(), UTF8) }
}

// ---- which monitors there are ----

/// Every screen showing a desktop
pub fn found() -> Vec<Found> {
    let names = names();
    let u = afterglow_native::glass::unit().max(1.0);
    macos::displays()
        .into_iter()
        .map(|(id, r)| {
            let mm = unsafe { CGDisplayScreenSize(id) };
            let long = |v: f64| v.round() as u32;
            Found {
                key: format!("{}#{}", model(unsafe { CGDisplayVendorNumber(id) }, unsafe { CGDisplayModelNumber(id) }), macos::uuid(id)),
                name: names.iter().find(|n| n.0 == id).map_or("monitor".into(), |n| n.1.clone()),
                x: (r.x * u).round() as i32,
                y: (r.y * u).round() as i32,
                w: long(r.w * u),
                h: long(r.h * u),
                px: pixels(id).unwrap_or((long(r.w), long(r.h))),
                mm: (long(mm.w.max(mm.h)), long(mm.w.min(mm.h))),
                screen: id as isize,
            }
        })
        .collect()
}

/// "SAM75CB": the maker's three letters, packed five bits each, and the
/// product's number, as Windows writes them too
fn model(vendor: u32, product: u32) -> String {
    let letter = |shift: u32| (b'@' + (vendor >> shift & 31) as u8) as char;
    format!("{}{}{}{:04X}", letter(10), letter(5), letter(0), product & 0xFFFF)
}

fn pixels(display: u32) -> Option<(u32, u32)> {
    unsafe {
        let mode = CGDisplayCopyDisplayMode(display);
        if mode.is_null() {
            return None;
        }
        let px = (CGDisplayModeGetPixelWidth(mode) as u32, CGDisplayModeGetPixelHeight(mode) as u32);
        CGDisplayModeRelease(mode);
        Some(px)
    }
}

/// Each screen's id, and its name as the Displays settings have it
fn names() -> Vec<(u32, String)> {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    crate::platform::on_main(|| unsafe {
        let screens: *mut AnyObject = msg_send![class!(NSScreen), screens];
        if screens.is_null() {
            return vec![];
        }
        let n: usize = msg_send![&*screens, count];
        (0..n)
            .filter_map(|i| {
                let screen: *mut AnyObject = msg_send![&*screens, objectAtIndex: i];
                let about: *mut AnyObject = msg_send![&*screen, deviceDescription];
                let key: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: c"NSScreenNumber".as_ptr()];
                let id: *mut AnyObject = msg_send![&*about, objectForKey: key];
                let name: *mut AnyObject = msg_send![&*screen, localizedName];
                if id.is_null() || name.is_null() {
                    return None;
                }
                let id: u32 = msg_send![&*id, unsignedIntValue];
                let name: *const c_char = msg_send![&*name, UTF8String];
                Some((id, CStr::from_ptr(name).to_string_lossy().into_owned()))
            })
            .collect()
    })
}

// ---- the line to one ----

pub struct Line {
    to: To,
    last: Mutex<Instant>,
}

enum To {
    /// the built-in screen
    BuiltIn(u32),
    /// an external one's IOAVService
    Cable(Ref),
}
// (used from the monitor's own thread only: monitors.rs)
unsafe impl Send for Line {}

impl Drop for Line {
    fn drop(&mut self) {
        if let To::Cable(service) = self.to {
            unsafe { CFRelease(service) };
        }
    }
}

type Write = unsafe extern "C" fn(Ref, u32, u32, *const c_void, u32) -> i32;
type Read = unsafe extern "C" fn(Ref, u32, u32, *mut c_void, u32) -> i32;
/// Where a monitor listens on the line, and where the computer does (DDC/CI)
const MONITOR: u32 = 0x37;
const HOST: u32 = 0x51;

impl Line {
    pub fn open(found: &Found) -> Option<Line> {
        let id = found.screen as u32;
        let to = if unsafe { CGDisplayIsBuiltin(id) } != 0 { To::BuiltIn(id) } else { To::Cable(line_of(id)?) };
        Some(Line { to, last: Mutex::new(Instant::now() - GAP) })
    }

    /// Read a setting. A message is dropped now and then: a few tries.
    pub fn get(&self, code: u8, tries: u32) -> Option<Value> {
        match self.to {
            To::BuiltIn(id) => (code == BRIGHTNESS).then(|| light(id)).flatten(),
            To::Cable(service) => (0..tries.max(1) * 2).find_map(|n| {
                // (some monitors want the checksum without the computer's address in it)
                let mut reply = [0u8; 11];
                self.ask(service, &message(&[0x01, code], n % 2 == 0), &mut reply)?;
                answer(&reply, code)
            }),
        }
    }

    /// Write a setting and read back what the monitor made of it (None: it
    /// doesn't say). Err: it didn't take the message.
    pub fn set(&self, code: u8, value: u32) -> Result<Option<Value>, ()> {
        if !SETTABLE.contains(&code) {
            return Err(());
        }
        match self.to {
            To::BuiltIn(id) => {
                if code != BRIGHTNESS || !set_light(id, value.max(LOWEST)) {
                    return Err(());
                }
                // (it glides there; what was asked is what it will be)
                Ok(Some(Value { now: value, max: 100 }))
            }
            To::Cable(service) => {
                let message = message(&[0x03, code, (value >> 8) as u8, value as u8], true);
                // nothing says it arrived, so it's sent twice, as is usual
                let took = (0..2).filter(|_| self.tell(service, &message).is_some()).count() > 0;
                if !took {
                    return Err(());
                }
                if code == INPUT {
                    return Ok(None); // it's showing another computer now
                }
                sleep(Duration::from_millis(200));
                Ok(self.get(code, 3))
            }
        }
    }

    /// The monitor's own list of what it can do, 32 bytes at a time; takes a second or two
    pub fn capabilities(&self) -> Option<String> {
        let To::Cable(service) = self.to else { return None };
        let mut said: Vec<u8> = Vec::new();
        for _ in 0..64 {
            let part = (0..4).find_map(|n| {
                let from = said.len() as u16;
                let mut reply = [0u8; 38];
                self.ask(service, &message(&[0xF3, (from >> 8) as u8, from as u8], n % 2 == 0), &mut reply)?;
                part(&reply, from)
            })?;
            if part.is_empty() {
                break;
            }
            said.extend(part);
        }
        let end = said.iter().position(|b| *b == 0).unwrap_or(said.len());
        (end > 0).then(|| String::from_utf8_lossy(&said[..end]).into_owned())
    }

    /// One message, not too soon after the last one
    fn tell(&self, service: Ref, message: &[u8]) -> Option<()> {
        let mut last = self.last.lock().unwrap();
        sleep(GAP.saturating_sub(last.elapsed()));
        let write: Write = unsafe { std::mem::transmute(function(IO_KIT, c"IOAVServiceWriteI2C")?) };
        let e = unsafe { write(service, MONITOR, HOST, message.as_ptr() as *const c_void, message.len() as u32) };
        *last = Instant::now();
        (e == 0).then_some(())
    }

    /// A message, and the monitor's reply to it
    fn ask(&self, service: Ref, message: &[u8], reply: &mut [u8]) -> Option<()> {
        self.tell(service, message)?;
        let mut last = self.last.lock().unwrap();
        sleep(GAP);
        let read: Read = unsafe { std::mem::transmute(function(IO_KIT, c"IOAVServiceReadI2C")?) };
        let e = unsafe { read(service, MONITOR, 0, reply.as_mut_ptr() as *mut c_void, reply.len() as u32) };
        *last = Instant::now();
        (e == 0).then_some(())
    }
}

/// A DDC/CI message after the address: its length, what it says, and all of
/// it XORed together with the monitor's address (and the computer's: `whole`)
fn message(says: &[u8], whole: bool) -> Vec<u8> {
    let mut m = vec![0x80 | says.len() as u8];
    m.extend(says);
    let start = (MONITOR as u8) << 1 ^ if whole { HOST as u8 } else { 0 };
    m.push(m.iter().fold(start, |a, b| a ^ b));
    m
}

/// Is a reply whole? (its last byte is all before it XORed with 50)
fn whole(reply: &[u8]) -> bool {
    reply.split_last().is_some_and(|(sum, rest)| rest.iter().fold(0x50, |a, b| a ^ b) == *sum)
}

/// A setting's reply: 6E 88 02, 0 (it has this code), the code, its kind, the
/// maximum and the value (two bytes each), the checksum
fn answer(reply: &[u8; 11], code: u8) -> Option<Value> {
    let two = |i: usize| (reply[i] as u32) << 8 | reply[i + 1] as u32;
    (whole(reply) && reply[2] == 0x02 && reply[3] == 0 && reply[4] == code).then(|| Value { now: two(8), max: two(6) })
}

/// A part of the list: 6E, 80 + length, E3, where it starts, the text, the
/// checksum. Empty: that was all.
fn part(reply: &[u8; 38], from: u16) -> Option<Vec<u8>> {
    let long = (reply[1] & 0x7F) as usize;
    if !(3..=35).contains(&long) || !whole(&reply[..long + 3]) || reply[2] != 0xE3 || u16::from_be_bytes([reply[3], reply[4]]) != from {
        return None;
    }
    Some(reply[5..long + 2].to_vec())
}

fn light(display: u32) -> Option<Value> {
    type Get = unsafe extern "C" fn(u32, *mut f32) -> i32;
    let get: Get = unsafe { std::mem::transmute(function(DISPLAY_SERVICES, c"DisplayServicesGetBrightness")?) };
    let mut b = 0f32;
    (unsafe { get(display, &mut b) } == 0).then(|| Value { now: (b.clamp(0.0, 1.0) * 100.0).round() as u32, max: 100 })
}

fn set_light(display: u32, percent: u32) -> bool {
    type Set = unsafe extern "C" fn(u32, f32) -> i32;
    let Some(f) = function(DISPLAY_SERVICES, c"DisplayServicesSetBrightness") else { return false };
    let set: Set = unsafe { std::mem::transmute(f) };
    unsafe { set(display, percent.min(100) as f32 / 100.0) == 0 }
}

/// The IOAVService of an external screen: CoreDisplay says where the screen
/// is in the registry, and the first line to an outside monitor after that
/// place is its own. None on an Intel Mac.
fn line_of(display: u32) -> Option<Ref> {
    type About = unsafe extern "C" fn(u32) -> Ref;
    type Open = unsafe extern "C" fn(Ref, u32) -> Ref;
    const PLANE: *const c_char = c"IOService".as_ptr();
    const RECURSIVELY: u32 = 1; // kIORegistryIterateRecursively
    let about: About = unsafe { std::mem::transmute(function(CORE_DISPLAY, c"CoreDisplay_DisplayCreateInfoDictionary")?) };
    let open: Open = unsafe { std::mem::transmute(function(IO_KIT, c"IOAVServiceCreateWithService")?) };
    unsafe {
        let info = about(display);
        if info.is_null() {
            return None;
        }
        let key = string(c"IODisplayLocation");
        let place = own_text(CFDictionaryGetValue(info, key));
        CFRelease(key);
        CFRelease(info);
        let place = place?;

        let mut all = 0;
        let root = IORegistryGetRootEntry(0);
        let e = IORegistryEntryCreateIterator(root, PLANE, RECURSIVELY, &mut all);
        IOObjectRelease(root);
        if e != 0 {
            return None;
        }
        let (mut there, mut line) = (false, None);
        while line.is_none() {
            let entry = IOIteratorNext(all);
            if entry == 0 {
                break;
            }
            let mut buffer = [0 as c_char; 1024];
            if !there {
                there = IORegistryEntryGetPath(entry, PLANE, buffer.as_mut_ptr()) == 0 && CStr::from_ptr(buffer.as_ptr()).to_string_lossy() == place;
            } else if IORegistryEntryGetName(entry, buffer.as_mut_ptr()) == 0 && CStr::from_ptr(buffer.as_ptr()) == c"DCPAVServiceProxy" {
                let key = string(c"Location");
                let location = IORegistryEntrySearchCFProperty(entry, PLANE, key, null(), RECURSIVELY);
                CFRelease(key);
                let outside = own_text(location).as_deref() == Some("External");
                if !location.is_null() {
                    CFRelease(location);
                }
                if outside {
                    let service = open(null(), entry);
                    line = (!service.is_null()).then_some(service);
                    IOObjectRelease(entry);
                    break;
                }
            }
            IOObjectRelease(entry);
        }
        IOObjectRelease(all);
        line
    }
}

/// The text of a string someone else holds (None: it isn't one)
unsafe fn own_text(string: Ref) -> Option<String> {
    unsafe { (!string.is_null() && CFGetTypeID(string) == CFStringGetTypeID()).then(|| text_of(CFRetain(string)))? }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_models_name_is_the_one_windows_has() {
        // SAM = 19, 1, 13; GSM = 7, 19, 13
        assert_eq!(model(19 << 10 | 1 << 5 | 13, 0x75CB), "SAM75CB");
        assert_eq!(model(7 << 10 | 19 << 5 | 13, 0x5C64), "GSM5C64");
    }

    #[test]
    fn messages_are_as_the_standard_has_them() {
        // "get brightness", with its checksum AC, and "set brightness to 50"
        assert_eq!(message(&[0x01, 0x10], true), [0x82, 0x01, 0x10, 0xAC]);
        assert_eq!(message(&[0x03, 0x10, 0x00, 0x32], true), [0x84, 0x03, 0x10, 0x00, 0x32, 0x9A]);
    }

    #[test]
    fn only_a_whole_reply_about_the_code_counts() {
        let mut r = [0x6E, 0x88, 0x02, 0x00, 0x10, 0x00, 0x00, 0x64, 0x00, 0x4B, 0];
        r[10] = r[..10].iter().fold(0x50, |a, b| a ^ b);
        assert_eq!(answer(&r, 0x10), Some(Value { now: 75, max: 100 }));
        assert_eq!(answer(&r, 0x12), None);
        r[9] = 0x4C;
        assert_eq!(answer(&r, 0x10), None);
        assert_eq!(answer(&[0; 11], 0x10), None);
    }

    #[test]
    fn a_list_comes_in_parts() {
        let make = |from: u8, text: &[u8]| {
            let mut r = [0u8; 38];
            (r[0], r[1], r[2], r[4]) = (0x6E, 0x80 | (text.len() as u8 + 3), 0xE3, from);
            r[5..5 + text.len()].copy_from_slice(text);
            r[5 + text.len()] = r[..5 + text.len()].iter().fold(0x50, |a, b| a ^ b);
            r
        };
        assert_eq!(part(&make(0, b"(vcp(10 12"), 0).as_deref(), Some(&b"(vcp(10 12"[..]));
        assert_eq!(part(&make(10, b""), 10), Some(vec![]));
        assert_eq!(part(&make(0, b"again"), 32), None);
        assert_eq!(part(&[0; 38], 0), None);
    }

    /// Only reads: this Mac's screens and whether they answer
    #[test]
    fn this_macs_screens_can_be_asked() {
        for f in found() {
            println!("{f:?}");
            let line = Line::open(&f);
            println!("  line: {}, brightness {:?}", line.is_some(), line.as_ref().and_then(|l| l.get(BRIGHTNESS, 2)));
            assert!(f.w > 0 && f.h > 0 && f.key.contains('#'));
        }
    }
}
