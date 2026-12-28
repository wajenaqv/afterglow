// Talking to monitors over DDC/CI, the control channel inside the video cable
// (Windows' dxva2). Each setting on a monitor is a "VCP code": a number from
// 00 to FF with a current value and a maximum. From Nubless
// (github.com/wajenaqv, MIT, the same author), with these mended on the way:
//
//   - a monitor is known by the path Windows gives it, not by its place in a
//     list, so two of the same model keep their own settings
//   - messages to one monitor are at least 50 ms apart, as the standard asks;
//     closer together some monitors drop them
//   - the choices offered are the ones the monitor says it has (vcp.rs)
//
// Nothing here is ever written unasked, and never a code that switches a
// monitor off, resets it, or (Samsung) changes its command set: only the few
// in SETTABLE.

use std::sync::Mutex;
use std::thread::sleep;
use std::time::{Duration, Instant};

use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{HANDLE, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{DISPLAY_DEVICEW, EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW};
use windows::core::{BOOL, PCWSTR};

use super::vcp::{Found, INPUT, SETTABLE, Value};

/// The least time between two messages to one monitor
const GAP: Duration = Duration::from_millis(50);

/// Every monitor Windows shows a desktop on
pub fn found() -> Vec<Found> {
    let mut screens: Vec<HMONITOR> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut screens as *mut _ as isize));
    }
    screens.into_iter().filter_map(describe).collect()
}

/// (Windows calls this once a monitor; `data` is the list)
unsafe extern "system" fn collect(screen: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    unsafe { (*(data.0 as *mut Vec<HMONITOR>)).push(screen) };
    true.into()
}

fn describe(screen: HMONITOR) -> Option<Found> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    unsafe { GetMonitorInfoW(screen, &mut info as *mut _ as *mut MONITORINFO) }.as_bool().then_some(())?;
    let r = info.monitorInfo.rcMonitor;
    let mut found = Found { key: text(&info.szDevice), name: "monitor".into(), x: r.left, y: r.top, w: (r.right - r.left) as u32, h: (r.bottom - r.top) as u32, px: ((r.right - r.left) as u32, (r.bottom - r.top) as u32), mm: (0, 0), screen: screen.0 as isize };
    // with this flag its id comes back as \\?\DISPLAY#SAM75CB#5&15243814&0&UID4353#{...}
    const INTERFACE_NAME: u32 = 1;
    let mut device = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
    if unsafe { EnumDisplayDevicesW(PCWSTR(info.szDevice.as_ptr()), 0, &mut device, INTERFACE_NAME) }.as_bool() {
        let path = text(&device.DeviceID);
        let parts: Vec<&str> = path.split('#').collect();
        if let [_, model, instance, ..] = parts[..] {
            found.key = format!("{model}#{instance}");
            let edid = edid(model, instance);
            let own = edid.as_deref().and_then(edid_name).unwrap_or_default();
            found.name = full_name(maker(model), &own, model);
            found.mm = edid.as_deref().map(edid_mm).unwrap_or_default();
        }
    }
    Some(found)
}

fn full_name(maker: &str, own: &str, model: &str) -> String {
    if own.is_empty() {
        format!("{maker} {model}").trim().to_string()
    } else if maker.is_empty() || own.to_lowercase().starts_with(&maker.to_lowercase()) {
        own.to_string()
    } else {
        format!("{maker} {own}")
    }
}

/// What the monitor says about itself (EDID), which Windows keeps in the registry
fn edid(model: &str, instance: &str) -> Option<Vec<u8>> {
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY, RegGetValueW};
    let path: Vec<u16> = format!("SYSTEM\\CurrentControlSet\\Enum\\DISPLAY\\{model}\\{instance}\\Device Parameters").encode_utf16().chain([0]).collect();
    let mut data = vec![0u8; 1024];
    let mut size = data.len() as u32;
    unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, PCWSTR(path.as_ptr()), windows::core::w!("EDID"), RRF_RT_REG_BINARY, None, Some(data.as_mut_ptr() as *mut _), Some(&mut size)) }.ok().ok()?;
    data.truncate(size as usize);
    (data.len() >= 128).then_some(data)
}

/// Its name: one of four 18-byte descriptors, the one tagged FC, ended by a line feed
fn edid_name(edid: &[u8]) -> Option<String> {
    let d = [54, 72, 90, 108].map(|at| &edid[at..at + 18]).into_iter().find(|d| d[..3] == [0, 0, 0] && d[3] == 0xFC)?;
    let name: String = d[5..].iter().take_while(|b| **b != 0x0A).map(|b| *b as char).collect();
    Some(name.trim().to_string())
}

/// Its picture's size in mm: from the detailed timing (to the mm), else the
/// whole centimetres at bytes 21 and 22
fn edid_mm(edid: &[u8]) -> (u32, u32) {
    let d = &edid[54..72];
    let fine = (d[12] as u32 | ((d[14] as u32 & 0xF0) << 4), d[13] as u32 | ((d[14] as u32 & 0x0F) << 8));
    let rough = (edid[21] as u32 * 10, edid[22] as u32 * 10);
    let timing = d[0] != 0 || d[1] != 0;
    // (some give an aspect ratio, 16 x 9 "mm", in place of a size)
    if timing && fine.0 > 100 && fine.1 > 50 { fine } else if rough.0 > 0 && rough.1 > 0 { rough } else { (0, 0) }
}

/// The first three letters of a model are its maker's registered code
fn maker(model: &str) -> &'static str {
    match model.get(..3).unwrap_or("") {
        "SAM" => "Samsung",
        "GSM" => "LG",
        "DEL" => "Dell",
        "ACI" | "AUS" => "Asus",
        "ACR" => "Acer",
        "BNQ" => "BenQ",
        "HWP" | "HPN" => "HP",
        "LEN" => "Lenovo",
        "MSI" => "MSI",
        "AOC" => "AOC",
        "GBT" => "Gigabyte",
        "PHL" => "Philips",
        "VSC" => "ViewSonic",
        _ => "",
    }
}

fn text(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

/// The line to one monitor. Every message can take 40 ms and more, so each
/// monitor's is used from a thread of its own (monitors.rs).
pub struct Line {
    handles: Vec<PHYSICAL_MONITOR>,
    last: Mutex<Instant>,
}

impl Drop for Line {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyPhysicalMonitors(&self.handles);
        }
    }
}

impl Line {
    pub fn open(found: &Found) -> Option<Line> {
        let screen = HMONITOR(found.screen as *mut _);
        let mut count = 0;
        unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(screen, &mut count) }.ok()?;
        let mut handles = vec![PHYSICAL_MONITOR::default(); count as usize];
        unsafe { GetPhysicalMonitorsFromHMONITOR(screen, &mut handles) }.ok()?;
        (!handles.is_empty()).then(|| Line { handles, last: Mutex::new(Instant::now() - GAP) })
    }

    fn handle(&self) -> HANDLE {
        // (more than one only when screens are mirrored: the first speaks for them)
        self.handles[0].hPhysicalMonitor
    }

    /// One message, not too soon after the last one
    fn send<T>(&self, message: impl FnOnce(HANDLE) -> T) -> T {
        let mut last = self.last.lock().unwrap();
        sleep(GAP.saturating_sub(last.elapsed()));
        let answer = message(self.handle());
        *last = Instant::now();
        answer
    }

    /// Read a setting. A message is dropped now and then: a few tries.
    pub fn get(&self, code: u8, tries: u32) -> Option<Value> {
        (0..tries).find_map(|_| {
            let (mut now, mut max) = (0, 0);
            let ok = self.send(|h| unsafe { GetVCPFeatureAndVCPFeatureReply(h, code, None, &mut now, Some(&mut max)) });
            (ok != 0).then_some(Value { now, max })
        })
    }

    /// Write a setting and read back what the monitor made of it (None: it
    /// doesn't say). Err: it didn't take the message.
    pub fn set(&self, code: u8, value: u32) -> Result<Option<Value>, ()> {
        if !SETTABLE.contains(&code) {
            return Err(());
        }
        let took = (0..3).any(|_| self.send(|h| unsafe { SetVCPFeature(h, code, value) }) != 0);
        if !took {
            return Err(());
        }
        if code == INPUT {
            return Ok(None); // it's showing another computer now
        }
        sleep(Duration::from_millis(200));
        Ok(self.get(code, 3))
    }

    /// The monitor's own list of what it can do; takes a second or two
    pub fn capabilities(&self) -> Option<String> {
        let mut length = 0;
        if self.send(|h| unsafe { GetCapabilitiesStringLength(h, &mut length) }) == 0 || length == 0 {
            return None;
        }
        let mut buffer = vec![0u8; length as usize];
        if self.send(|h| unsafe { CapabilitiesRequestAndCapabilitiesReply(h, &mut buffer) }) == 0 {
            return None;
        }
        let end = buffer.iter().position(|b| *b == 0).unwrap_or(buffer.len());
        Some(String::from_utf8_lossy(&buffer[..end]).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::super::vcp::{colours, inputs};
    use super::*;

    #[test]
    fn reads_a_name_and_a_size() {
        let mut edid = vec![0u8; 128];
        (edid[21], edid[22]) = (60, 34);
        assert_eq!(edid_mm(&edid), (600, 340));
        // 597 x 336 mm in the detailed timing
        (edid[54], edid[66], edid[67], edid[68]) = (1, 0x55, 0x50, 0x21);
        assert_eq!(edid_mm(&edid), (597, 336));
        edid[75] = 0xFC;
        edid[77..85].copy_from_slice(b"27GL850\n");
        assert_eq!(edid_name(&edid).as_deref(), Some("27GL850"));
        assert_eq!(full_name("LG", "LG ULTRAGEAR", "GSM5C64"), "LG ULTRAGEAR");
        assert_eq!(full_name("Dell", "", "DEL40F0"), "Dell DEL40F0");
    }

    /// This PC's monitors, only read: `cargo test --lib live_ddc -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_ddc() {
        for f in found() {
            println!("{f:?}");
            let Some(line) = Line::open(&f) else {
                println!("  no line to it");
                continue;
            };
            for code in SETTABLE {
                println!("  {code:02x}: {:?}", line.get(*code, 3));
            }
            let caps = line.capabilities();
            println!("  {caps:?}\n  {:?}\n  {:?}", colours(f.model(), caps.as_deref()), inputs(f.model(), caps.as_deref()));
        }
    }
}
