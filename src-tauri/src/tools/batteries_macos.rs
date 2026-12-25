// Battery levels a Mac knows (batteries.rs): Bluetooth devices with a level
// (AirPods, Magic Mouse and Keyboard, many headsets) from `system_profiler`,
// as System Information shows them, and game controllers from the Game
// Controller framework. Neither needs a permission.
//
// Logitech devices are batteries_logitech.rs's. One that is also a mouse or
// keyboard to the Mac may only be opened with Input Monitoring allowed, which
// is asked for on the tool's page, never by itself.

use std::ffi::CStr;
use std::process::Command;

use objc2::runtime::AnyObject;
use objc2::{class, msg_send, sel};
use serde_json::Value;

use super::batteries::{Reading, kind_of};

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOHIDCheckAccess(request: u32) -> u32;
    fn IOHIDRequestAccess(request: u32) -> bool;
}
#[link(name = "GameController", kind = "framework")]
unsafe extern "C" {}

const LISTEN: u32 = 1; // kIOHIDRequestTypeListenEvent

pub fn may_listen() -> bool {
    unsafe { IOHIDCheckAccess(LISTEN) == 0 } // kIOHIDAccessTypeGranted
}

/// macOS asks the person (the first time), and lists AfterGlow under Privacy
/// & Security → Input Monitoring; that page opens too, for a "no" from before
pub fn ask_to_listen() {
    if !unsafe { IOHIDRequestAccess(LISTEN) } {
        let _ = Command::new("open").arg("x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent").spawn();
    }
}

pub fn read() -> Vec<Reading> {
    let mut all = Command::new("/usr/sbin/system_profiler")
        .args(["SPBluetoothDataType", "-json"])
        .output()
        .ok()
        .and_then(|o| serde_json::from_slice(&o.stdout).ok())
        .map_or(vec![], |v| bluetooth(&v));
    all.extend(crate::platform::on_main(controllers));
    all
}

/// The connected devices with a level in system_profiler's answer
fn bluetooth(v: &Value) -> Vec<Reading> {
    let mut out = Vec::new();
    for part in v["SPBluetoothDataType"].as_array().into_iter().flatten() {
        for device in part["device_connected"].as_array().into_iter().flatten().filter_map(Value::as_object) {
            for (name, d) in device {
                let percent = |key: &str| d[key].as_str()?.trim_end_matches('%').trim().parse::<u8>().ok().filter(|p| *p <= 100);
                // earbuds: the lower of the two
                let sides = [percent("device_batteryLevelLeft"), percent("device_batteryLevelRight")];
                let Some(level) = percent("device_batteryLevelMain").or(sides.into_iter().flatten().min()) else { continue };
                let kind = match kind_of(name) {
                    "" => match d["device_minorType"].as_str().unwrap_or("") {
                        "Gamepad" => "controller",
                        other => kind_of(other),
                    },
                    known => known,
                };
                let id = d["device_address"].as_str().unwrap_or(name);
                out.push(Reading { id: format!("bluetooth:{id}"), system: name.clone(), kind, level, rough: false, charging: false, via: "Bluetooth" });
            }
        }
    }
    out
}

/// Game controllers (Xbox, PlayStation, Switch). On the main thread.
fn controllers() -> Vec<Reading> {
    let mut out: Vec<Reading> = Vec::new();
    unsafe {
        let all: *mut AnyObject = msg_send![class!(GCController), controllers];
        let n: usize = if all.is_null() { 0 } else { msg_send![&*all, count] };
        for i in 0..n {
            let pad: *mut AnyObject = msg_send![&*all, objectAtIndex: i];
            // (from macOS 11)
            let knows: bool = msg_send![&*pad, respondsToSelector: sel!(battery)];
            let battery: *mut AnyObject = if knows { msg_send![&*pad, battery] } else { std::ptr::null_mut() };
            if battery.is_null() {
                continue; // on a cable, or it doesn't say
            }
            let level: f32 = msg_send![&*battery, batteryLevel];
            let state: isize = msg_send![&*battery, batteryState]; // -1 not known, 0 in use, 1 charging, 2 full
            if state < 0 {
                continue;
            }
            let name: *mut AnyObject = msg_send![&*pad, vendorName];
            let text: *const std::ffi::c_char = if name.is_null() { std::ptr::null() } else { msg_send![&*name, UTF8String] };
            let system = if text.is_null() { "Game controller".to_string() } else { CStr::from_ptr(text).to_string_lossy().into_owned() };
            // (they have no number of their own: a second of the same kind is "2")
            let same = out.iter().filter(|o| o.system == system).count();
            let id = if same == 0 { format!("controller:{system}") } else { format!("controller:{system}:{}", same + 1) };
            out.push(Reading { id, system, kind: "controller", level: (level.clamp(0.0, 1.0) * 100.0).round() as u8, rough: false, charging: state == 1, via: "game controller" });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connected_devices_with_a_level() {
        let v: Value = serde_json::json!({ "SPBluetoothDataType": [{
            "controller_properties": { "controller_state": "attrib_on" },
            "device_connected": [
                { "Sam's AirPods Pro": { "device_address": "AA:BB", "device_batteryLevelCase": "20%", "device_batteryLevelLeft": "81%", "device_batteryLevelRight": "78%", "device_minorType": "Headphones" } },
                { "Desk": { "device_address": "CC:DD", "device_batteryLevelMain": "64%", "device_minorType": "Mouse" } },
                { "Watch": { "device_address": "EE:FF" } }
            ],
            "device_not_connected": [{ "Old": { "device_batteryLevelMain": "10%" } }]
        }]});
        let got: Vec<_> = bluetooth(&v).into_iter().map(|r| (r.id, r.kind, r.level)).collect();
        assert_eq!(got, [("bluetooth:AA:BB".to_string(), "earbuds", 78), ("bluetooth:CC:DD".to_string(), "mouse", 64)]);
        assert!(bluetooth(&Value::Null).is_empty());
    }

    #[test]
    fn asking_is_harmless() {
        let _ = may_listen();
        assert!(controllers().iter().all(|r| r.level <= 100));
    }
}
