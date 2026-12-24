// Sound outputs on a Mac (sound.rs decides, this does): Core Audio, all of it
// public. An app can't be given an output of its own here: macOS has no such
// setting (apps that offer it route the sound through themselves), so
// `playing` finds nobody and the page leaves the rules out.

use std::ffi::c_void;
use std::ptr::null;

use super::macos::{Ref, text_of};

pub struct Device {
    pub id: String,
    pub name: String,
}

/// Why Core Audio didn't do it
pub struct Refused(i32);
impl Refused {
    pub fn message(&self) -> String {
        format!("Core Audio says {}", self.0)
    }
}

#[repr(C)]
struct Address {
    what: u32,
    scope: u32,
    element: u32,
}

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyDataSize(object: u32, address: *const Address, qualifier_size: u32, qualifier: *const c_void, size: *mut u32) -> i32;
    fn AudioObjectGetPropertyData(object: u32, address: *const Address, qualifier_size: u32, qualifier: *const c_void, size: *mut u32, data: *mut c_void) -> i32;
    fn AudioObjectSetPropertyData(object: u32, address: *const Address, qualifier_size: u32, qualifier: *const c_void, size: u32, data: *const c_void) -> i32;
}

/// Core Audio names its properties with four letters
const fn four(name: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*name)
}
const SYSTEM: u32 = 1; // kAudioObjectSystemObject
const GLOBAL: u32 = four(b"glob");
const OUTPUT: u32 = four(b"outp");
const DEVICES: u32 = four(b"dev#");
const MAIN: u32 = four(b"dOut");
const STREAMS: u32 = four(b"stm#");
const UID: u32 = four(b"uid ");
const NAME: u32 = four(b"lnam");
const HIDDEN: u32 = four(b"hidn");
const CAN_BE_MAIN: u32 = four(b"dflt");

fn at(what: u32, scope: u32) -> Address {
    Address { what, scope, element: 0 }
}

/// A list of numbers (devices, streams)
fn list(object: u32, what: u32, scope: u32) -> Vec<u32> {
    let address = at(what, scope);
    let mut size = 0u32;
    unsafe {
        if AudioObjectGetPropertyDataSize(object, &address, 0, null(), &mut size) != 0 || size == 0 {
            return vec![];
        }
        let mut found = vec![0u32; size as usize / 4];
        if AudioObjectGetPropertyData(object, &address, 0, null(), &mut size, found.as_mut_ptr() as *mut c_void) != 0 {
            return vec![];
        }
        found.truncate(size as usize / 4);
        found
    }
}

fn number(object: u32, what: u32, scope: u32) -> Option<u32> {
    let (mut n, mut size) = (0u32, 4u32);
    let ok = unsafe { AudioObjectGetPropertyData(object, &at(what, scope), 0, null(), &mut size, &mut n as *mut u32 as *mut c_void) } == 0;
    ok.then_some(n)
}

fn text(object: u32, what: u32) -> Option<String> {
    let mut string: Ref = null();
    let mut size = size_of::<Ref>() as u32;
    let ok = unsafe { AudioObjectGetPropertyData(object, &at(what, GLOBAL), 0, null(), &mut size, &mut string as *mut Ref as *mut c_void) } == 0;
    if ok { text_of(string) } else { None }
}

/// The devices that can play sound, as the Sound settings list them
fn outputs() -> Vec<u32> {
    list(SYSTEM, DEVICES, GLOBAL)
        .into_iter()
        .filter(|d| !list(*d, STREAMS, OUTPUT).is_empty())
        .filter(|d| number(*d, HIDDEN, GLOBAL).unwrap_or(0) == 0 && number(*d, CAN_BE_MAIN, OUTPUT).unwrap_or(1) != 0)
        .collect()
}

pub fn devices() -> Vec<Device> {
    outputs().into_iter().filter_map(|d| Some(Device { id: text(d, UID)?, name: text(d, NAME)? })).collect()
}

/// The one macOS plays on
pub fn default() -> Option<String> {
    number(SYSTEM, MAIN, GLOBAL).filter(|d| *d != 0).and_then(|d| text(d, UID))
}

/// Apps with sound open: not asked (see the top)
pub fn playing() -> Vec<(u32, String)> {
    vec![]
}

/// Play on this output from now on
pub fn set_default(id: &str) -> Result<(), Refused> {
    let device = outputs().into_iter().find(|d| text(*d, UID).as_deref() == Some(id)).ok_or(Refused(0))?;
    match unsafe { AudioObjectSetPropertyData(SYSTEM, &at(MAIN, GLOBAL), 0, null(), 4, &device as *const u32 as *const c_void) } {
        0 => Ok(()),
        e => Err(Refused(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads this Mac's outputs, and sets the main one to what it already is
    #[test]
    fn the_outputs_are_read_and_left_as_they_are() {
        let all = devices();
        for d in &all {
            println!("{} ({})", d.name, d.id);
            assert!(!d.id.is_empty() && !d.name.is_empty());
        }
        // (a build machine may have none)
        if let Some(main) = default() {
            assert!(all.iter().any(|d| d.id == main), "the main output isn't in the list");
            assert!(set_default(&main).is_ok());
            assert_eq!(default(), Some(main));
        }
        assert!(set_default("no such output").is_err());
    }

    #[test]
    fn a_string_goes_there_and_back() {
        use super::super::macos::{CFStringCreateWithCString, UTF8};
        use std::ffi::CString;
        let s = CString::new("Haut-parleurs é").unwrap();
        assert_eq!(text_of(unsafe { CFStringCreateWithCString(null(), s.as_ptr(), UTF8) }).as_deref(), Some("Haut-parleurs é"));
    }
}
