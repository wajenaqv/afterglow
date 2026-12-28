// Battery levels Windows itself knows (batteries.rs): Bluetooth devices, as
// Settings → Bluetooth shows them, and Xbox controllers on their own adapter.
// AirPods don't tell Windows theirs.

use std::collections::BTreeMap;

use windows::Win32::Devices::DeviceAndDriverInstallation::{CM_Get_DevNode_PropertyW, CM_Get_Device_ID_ListW, CM_Get_Device_ID_List_SizeW, CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CR_SUCCESS};
use windows::Win32::Devices::Properties::DEVPROPTYPE;
use windows::Win32::Foundation::DEVPROPKEY;
use windows::Win32::UI::Input::XboxController::{BATTERY_DEVTYPE_GAMEPAD, XINPUT_BATTERY_INFORMATION, XInputGetBatteryInformation};
use windows::core::{GUID, HSTRING, PCWSTR};

use super::batteries::{Reading, kind_of};

const LEVEL: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5), pid: 2 };
const CONNECTED: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x83DA6326_97A6_4088_9453_A1923F573B29), pid: 15 };
const NAME: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0xA45C254E_DF1C_4EFD_8020_67D146A850E0), pid: 14 };
const CLASS: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x2BD67D8B_8BEB_48D5_87E0_6CDA3428040A), pid: 10 };

pub fn read() -> Vec<Reading> {
    let mut all = bluetooth();
    // (one on Bluetooth is in that list already, with a better number)
    if !all.iter().any(|r| r.kind == "controller") {
        all.extend(controllers());
    }
    all
}

/// Each Bluetooth device is several entries: itself (its name, whether it's
/// connected) and its services, one of which has the level
#[derive(Default)]
struct Found {
    name: String,
    level: Option<u8>,
    connected: bool,
    kind: &'static str,
}

fn bluetooth() -> Vec<Reading> {
    let mut found: BTreeMap<String, Found> = BTreeMap::new();
    for id in ["BTHENUM", "BTHLE", "BTHLEDEVICE"].iter().flat_map(|e| entries(e)) {
        let Some(address) = address(&id) else { continue };
        let mut node = 0;
        if unsafe { CM_Locate_DevNodeW(&mut node, &HSTRING::from(&id), CM_LOCATE_DEVNODE_NORMAL) } != CR_SUCCESS {
            continue;
        }
        let f = found.entry(address).or_default();
        if let Some(&[level]) = property(node, &LEVEL).as_deref() {
            f.level = (level <= 100).then_some(level).or(f.level);
        }
        let itself = id.to_uppercase().contains(r"\DEV_");
        if itself {
            f.connected |= property(node, &CONNECTED).is_some_and(|v| v.first().is_some_and(|b| *b != 0));
            if let Some(class) = property(node, &CLASS).and_then(|v| v.try_into().ok()) {
                f.kind = kind_of_class(u32::from_le_bytes(class));
            }
        }
        if itself || f.name.is_empty() {
            if let Some(name) = property(node, &NAME) {
                let wide: Vec<u16> = name.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).take_while(|c| *c != 0).collect();
                f.name = String::from_utf16_lossy(&wide);
            }
        }
    }
    found
        .into_iter()
        .filter_map(|(address, f)| {
            // (Windows remembers the level of one that's gone)
            let level = f.level.filter(|_| f.connected)?;
            let kind = if f.kind.is_empty() { kind_of(&f.name) } else { f.kind };
            let system = if f.name.is_empty() { "Bluetooth device".into() } else { f.name };
            Some(Reading { id: format!("bluetooth:{address}"), system, kind, level, rough: false, charging: false, via: "Bluetooth" })
        })
        .collect()
}

/// The ids of what an enumerator has that's there now
fn entries(enumerator: &str) -> Vec<String> {
    const OF_ENUMERATOR_PRESENT: u32 = 0x1 | 0x100; // CM_GETIDLIST_FILTER_ENUMERATOR | _PRESENT
    let of = HSTRING::from(enumerator);
    let mut size = 0;
    unsafe {
        if CM_Get_Device_ID_List_SizeW(&mut size, PCWSTR(of.as_ptr()), OF_ENUMERATOR_PRESENT) != CR_SUCCESS || size == 0 {
            return vec![];
        }
        let mut ids = vec![0u16; size as usize];
        if CM_Get_Device_ID_ListW(PCWSTR(of.as_ptr()), &mut ids, OF_ENUMERATOR_PRESENT) != CR_SUCCESS {
            return vec![];
        }
        ids.split(|c| *c == 0).filter(|id| !id.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

fn property(node: u32, key: &DEVPROPKEY) -> Option<Vec<u8>> {
    let mut kind = DEVPROPTYPE::default();
    let mut value = [0u8; 512];
    let mut size = value.len() as u32;
    let done = unsafe { CM_Get_DevNode_PropertyW(node, key, &mut kind, Some(value.as_mut_ptr()), &mut size, 0) };
    (done == CR_SUCCESS).then(|| value[..size as usize].to_vec())
}

/// The device's address in an entry's id: BTHENUM\DEV_AABBCCDDEEFF\... or,
/// for a service, at the end: ...\7&1A2B&0&AABBCCDDEEFF_C00000000. A
/// service's own number ends in 12 such digits too, so not from the middle.
fn address(id: &str) -> Option<String> {
    let id = id.to_uppercase();
    let is = |s: &&str| s.len() == 12 && s.bytes().all(|b| b.is_ascii_hexdigit());
    let parts = |s: &'static str, of: &str| of.split(|c| s.contains(c)).map(String::from).collect::<Vec<_>>();
    if let Some((_, rest)) = id.split_once("DEV_") {
        // (BTHLEDEVICE\{service}_DEV_VID&..._AABBCCDDEEFF\...)
        let first = rest.split('\\').next().unwrap_or("");
        return parts("_&", first).iter().map(String::as_str).filter(is).next_back().map(String::from);
    }
    let last = id.rsplit('\\').next()?;
    parts("_&", last).iter().map(String::as_str).find(is).filter(|a| *a != "000000000000").map(String::from)
}

/// Bluetooth's "class of device"
fn kind_of_class(class: u32) -> &'static str {
    let (major, minor) = (class >> 8 & 0x1f, class >> 2 & 0x3f);
    match (major, minor) {
        (2, _) => "phone",
        (4, 1 | 2 | 6) => "headset",
        (4, 5 | 7) => "speaker",
        (5, m) if matches!(m & 0xf, 1 | 2) => "controller",
        (5, m) => match m >> 4 {
            1 | 3 => "keyboard",
            2 => "mouse",
            _ => "",
        },
        _ => "",
    }
}

/// Xbox controllers only say full, medium, low or empty
fn controllers() -> Vec<Reading> {
    (0..4)
        .filter_map(|i| {
            let mut info = XINPUT_BATTERY_INFORMATION::default();
            let done = unsafe { XInputGetBatteryInformation(i, BATTERY_DEVTYPE_GAMEPAD, &mut info) };
            // (1: on a cable; 0 and 255: nobody, or not known)
            if done != 0 || !matches!(info.BatteryType.0, 2 | 3) {
                return None;
            }
            let level = [5, 25, 60, 100][info.BatteryLevel.0.min(3) as usize];
            Some(Reading { id: format!("xbox:{i}"), system: format!("Xbox controller {}", i + 1), kind: "controller", level, rough: true, charging: false, via: "Xbox wireless" })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_from_ids() {
        let hands_free = r"BTHENUM\{0000111E-0000-1000-8000-00805F9B34FB}_VID&0001054C_PID&0D58\7&2C1B3A4D&0&F84E17AABBCC_C00000000";
        assert_eq!(address(hands_free).as_deref(), Some("F84E17AABBCC"));
        assert_eq!(address(r"BTHENUM\DEV_F84E17AABBCC\7&2C1B3A4D&0&BLUETOOTHDEVICE_F84E17AABBCC").as_deref(), Some("F84E17AABBCC"));
        assert_eq!(address(r"BTHLE\Dev_d0c1b2a39485\8&1a2b3c&0&d0c1b2a39485").as_deref(), Some("D0C1B2A39485"));
        assert_eq!(address(r"BTHLEDEVICE\{0000180F-0000-1000-8000-00805F9B34FB}_DEV_VID&02045E_PID&0B13_REV&0517_D0C1B2A39485\9&1A&0&0020").as_deref(), Some("D0C1B2A39485"));
        assert_eq!(address(r"BTHENUM\{0000110A-0000-1000-8000-00805F9B34FB}_LOCALMFG&0000\7&2C1B3A4D&0&000000000000_00000000"), None);
    }

    #[test]
    fn kinds_from_the_class() {
        assert_eq!([0x240404, 0x240418, 0x240414, 0x002580, 0x002540, 0x002508, 0x5a020c, 0].map(kind_of_class), ["headset", "headset", "speaker", "mouse", "keyboard", "controller", "phone", ""]);
    }

    #[test]
    fn looking_is_harmless() {
        assert!(read().iter().all(|r| r.level <= 100));
    }
}
