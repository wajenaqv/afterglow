// Battery levels of Logitech devices (batteries.rs), over HID++ 2.0, the
// protocol Logitech documents: on its receivers and over Bluetooth, on both
// systems. Works beside G HUB and Options, which ask the same way.
//
// A message is 20 bytes: 0x11, the device (1 to 6 on a receiver, 0xff one
// connected directly), the feature's index, the function with our own number
// in its low half (so answers to others aren't taken for ours), and what it
// takes. Feature 0 finds the index of the others. Only questions are asked.

use std::collections::BTreeMap;
use std::ffi::CString;
use std::time::{Duration, Instant};

use hidapi::{HidApi, HidDevice};

use super::batteries::{Reading, kind_of};

const LOGITECH: u16 = 0x046d;
const LONG: u8 = 0x11;
/// Our number in every question
const US: u8 = 0x0b;
/// A device that's awake answers within a few ms; a sleeping one not at all
const PATIENCE: Duration = Duration::from_millis(250);

// features
const ABOUT: u16 = 0x0003;
const NAME: u16 = 0x0005;
const LEVEL: u16 = 0x1000;
const VOLTAGE: u16 = 0x1001;
const UNIFIED: u16 = 0x1004;

/// `keyboards`: may ones that are also a mouse or keyboard be opened (a Mac
/// wants permission for that). With the devices, whether one was left alone for it.
pub fn read(keyboards: bool) -> (Vec<Reading>, bool) {
    let (mut out, mut skipped): (Vec<Reading>, bool) = (Vec::new(), false);
    let Ok(api) = HidApi::new() else { return (out, skipped) };
    // Windows has a device for each kind of message, a Mac one for them all
    // that's listed once a kind: every path with the kinds it takes
    let mut paths: BTreeMap<CString, (u16, Vec<(u16, u16)>)> = BTreeMap::new();
    for d in api.device_list().filter(|d| d.vendor_id() == LOGITECH) {
        paths.entry(d.path().to_owned()).or_insert((d.product_id(), vec![])).1.push((d.usage_page(), d.usage()));
    }
    for (path, (product, kinds)) in paths {
        if !kinds.iter().any(|k| takes_long(*k)) {
            continue;
        }
        if !keyboards && kinds.iter().any(|k| types(*k)) {
            skipped = true;
            continue;
        }
        let Ok(device) = api.open_path(&path) else { continue };
        let receiver = product >> 8 == 0xc5;
        for at in if receiver { 1..=6 } else { 0xff..=0xff } {
            if let Some(r) = read_one(&device, at, receiver) {
                if !out.iter().any(|o| o.id == r.id) {
                    out.push(r);
                }
            }
        }
    }
    (out, skipped)
}

/// The kind of HID++'s 20 byte messages (page 0xff00 on a receiver, 0xff43 directly)
fn takes_long((page, usage): (u16, u16)) -> bool {
    (page == 0xff00 || page == 0xff43) && usage & 0xff == 2
}
/// A mouse or keyboard itself
fn types(kind: (u16, u16)) -> bool {
    matches!(kind, (1, 2) | (1, 6))
}

fn read_one(device: &HidDevice, at: u8, receiver: bool) -> Option<Reading> {
    let feature = |id: u16| ask(device, at, 0, 0, &id.to_be_bytes()).map(|r| r[0]).filter(|i| *i != 0);
    // (nobody there, or asleep: the first question is the only one)
    ask(device, at, 0, 1, &[0, 0, 0x5a]).filter(|r| r[2] == 0x5a)?;
    let (level, charging) = if let Some(i) = feature(UNIFIED) {
        unified(&ask(device, at, i, 1, &[])?)?
    } else if let Some(i) = feature(LEVEL) {
        level(&ask(device, at, i, 0, &[])?)?
    } else {
        voltage(&ask(device, at, feature(VOLTAGE)?, 0, &[])?)?
    };
    let (mut system, mut kind) = (String::new(), "");
    if let Some(i) = feature(NAME) {
        let long = ask(device, at, i, 0, &[]).map_or(0, |r| r[0] as usize);
        while system.len() < long {
            let Some(part) = ask(device, at, i, 1, &[system.len() as u8]) else { break };
            let part: String = part.iter().take(long - system.len()).filter(|c| c.is_ascii_graphic() || **c == b' ').map(|c| *c as char).collect();
            if part.is_empty() {
                break;
            }
            system += &part;
        }
        kind = ask(device, at, i, 2, &[]).map_or("", |r| kind_named(r[0]));
    }
    if kind.is_empty() {
        kind = kind_of(&system);
    }
    if system.is_empty() {
        system = "Logitech device".into();
    }
    // its own number, so it's the same device on a cable and on another receiver
    let unit = feature(ABOUT).and_then(|i| ask(device, at, i, 0, &[])).map(|r| r[1..5].iter().map(|b| format!("{b:02x}")).collect::<String>()).filter(|u| u != "00000000");
    let id = format!("logitech:{}", unit.unwrap_or_else(|| system.clone()));
    Some(Reading { id, system, kind, level, rough: false, charging, via: if receiver { "Logitech receiver" } else { "Logitech, connected directly" } })
}

/// Ask, and wait for the answer to it: the 16 bytes after its header
fn ask(device: &HidDevice, at: u8, feature: u8, function: u8, with: &[u8]) -> Option<[u8; 16]> {
    let mut out = [0u8; 20];
    out[..4].copy_from_slice(&[LONG, at, feature, function << 4 | US]);
    out[4..4 + with.len()].copy_from_slice(with);
    device.write(&out).ok()?;
    let until = Instant::now() + PATIENCE;
    loop {
        let left = until.checked_duration_since(Instant::now())?;
        let mut got = [0u8; 64];
        let n = device.read_timeout(&mut got, left.as_millis() as i32).ok()?;
        match answer(&got[..n], &out) {
            Heard::Answer(a) => return Some(a),
            Heard::No => return None,
            Heard::Other => {}
        }
    }
}

enum Heard {
    Answer([u8; 16]),
    /// it can't
    No,
    /// news of its own, or an answer to somebody else
    Other,
}

fn answer(got: &[u8], asked: &[u8; 20]) -> Heard {
    if got.len() < 7 || got[1] != asked[1] {
        return Heard::Other;
    }
    // 0xff: the device's no, 0x8f: the receiver's; then what was asked
    if (got[2] == 0xff || got[2] == 0x8f) && got[3..5] == asked[2..4] {
        return Heard::No;
    }
    if got.len() < 20 || got[0] != LONG || got[2..4] != asked[2..4] {
        return Heard::Other;
    }
    Heard::Answer(got[4..20].try_into().unwrap())
}

/// Feature 0x1004: percent, a rough level (1 critical, 2 low, 4 good, 8
/// full) for those that don't count in percent, and whether it charges
fn unified(r: &[u8; 16]) -> Option<(u8, bool)> {
    let percent = match (r[0], r[1]) {
        (p @ 1..=100, _) => p,
        (_, 1) => 5,
        (_, 2) => 20,
        (_, 4) => 60,
        (_, 8) => 100,
        _ => return None,
    };
    Some((percent, matches!(r[2], 1 | 2)))
}

/// Feature 0x1000: percent, the next step down, and what it's doing
/// (0 in use, 1 charging, 2 nearly full, 3 full, 4 charging slowly)
fn level(r: &[u8; 16]) -> Option<(u8, bool)> {
    // (while it charges some say 0: not known)
    (1..=100).contains(&r[0]).then_some((r[0], matches!(r[2], 1 | 2 | 4)))
}

/// Feature 0x1001: millivolts, and the top bit of the flags for a charger.
/// Percent from the usual curve of one lithium cell.
fn voltage(r: &[u8; 16]) -> Option<(u8, bool)> {
    const CURVE: [(u16, u8); 9] = [(3500, 0), (3650, 5), (3700, 12), (3750, 25), (3800, 42), (3870, 57), (3950, 71), (4050, 86), (4180, 100)];
    let mv = u16::from_be_bytes([r[0], r[1]]);
    if !(3000..=4500).contains(&mv) {
        return None;
    }
    let percent = CURVE
        .windows(2)
        .find(|w| mv < w[1].0)
        .map_or(100, |w| if mv <= w[0].0 { w[0].1 } else { w[0].1 + ((mv - w[0].0) as u32 * (w[1].1 - w[0].1) as u32 / (w[1].0 - w[0].0) as u32) as u8 });
    Some((percent, r[2] & 0x80 != 0))
}

/// Feature 0x0005's kinds
fn kind_named(n: u8) -> &'static str {
    match n {
        0 => "keyboard",
        1 => "remote",
        2 => "number pad",
        3 => "mouse",
        4 => "trackpad",
        5 => "trackball",
        6 => "presenter",
        8 => "headset",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(bytes: &[u8]) -> [u8; 16] {
        let mut r = [0; 16];
        r[..bytes.len()].copy_from_slice(bytes);
        r
    }

    #[test]
    fn levels_as_devices_say_them() {
        assert_eq!(unified(&said(&[66, 8, 0, 0])), Some((66, false)));
        assert_eq!(unified(&said(&[0, 2, 1])), Some((20, true)));
        assert_eq!(unified(&said(&[0, 0, 0])), None);
        assert_eq!(level(&said(&[50, 20, 0])), Some((50, false)));
        assert_eq!(level(&said(&[0, 0, 1])), None);
        assert_eq!(voltage(&said(&[0x0e, 0xd8, 0x80])), Some((42, true))); // 3.8 V
        assert_eq!(voltage(&said(&[0x10, 0x68, 0])), Some((100, false))); // 4.2 V
        assert_eq!(voltage(&said(&[0x0d, 0x48, 0])), Some((0, false))); // 3.4 V
        assert_eq!(voltage(&said(&[0, 0, 0])), None);
    }

    #[test]
    fn only_the_answer_to_our_question_counts() {
        let mut asked = [0u8; 20];
        asked[..4].copy_from_slice(&[LONG, 1, 6, 0x10 | US]);
        let mut got = asked;
        got[4] = 66;
        assert!(matches!(answer(&got, &asked), Heard::Answer(a) if a[0] == 66));
        // G HUB's answer, another device's, the mouse's own news
        for (i, v) in [(3, 0x11), (1, 2), (2, 9)] {
            let mut other = got;
            other[i] = v;
            assert!(matches!(answer(&other, &asked), Heard::Other));
        }
        assert!(matches!(answer(&[0x10, 1, 0x8f, 6, 0x10 | US, 8, 0], &asked), Heard::No));
        assert!(matches!(answer(&[], &asked), Heard::Other));
    }

    #[test]
    fn the_right_part_of_the_device_is_opened() {
        assert!(takes_long((0xff00, 2)) && takes_long((0xff43, 0x0202)));
        assert!(!takes_long((0xff00, 1)) && !takes_long((1, 2)));
        assert!(types((1, 6)) && !types((0xff00, 2)));
    }
}
