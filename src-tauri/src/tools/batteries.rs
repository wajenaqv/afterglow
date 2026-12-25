// Batteries: how full your wireless devices are, as bars in a corner of the
// desktop (hover.rs "batteries", drawn by native/src/overlay/corners.rs), with
// an amber mark there when one runs low.
//
// While the tool is on, a thread reads every few minutes and on a nudge:
//   batteries_logitech.rs  Logitech mice, keyboards and headsets (both systems)
//   batteries_windows.rs   Bluetooth devices, Xbox controllers
//   batteries_macos.rs     Bluetooth devices (AirPods, Magic Mouse ...), game controllers
// Each only asks for a level and changes nothing on the device. A device that
// doesn't answer is asleep or away: its last level stays, with its age, for KEEP.
//
// Levels, names and ids stay on this computer; the log only says how many
// devices there are.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use super::{Tools, one_of};
use crate::host::{self, Host};
use crate::settings;

const EVERY: Duration = Duration::from_secs(180);
/// ... and this soon while one is asleep, or none has been found (it may be)
const SOON: Duration = Duration::from_secs(60);
/// A device not heard from this long is forgotten, ms
const KEEP: u64 = 24 * 3_600_000;
const LOWS: &[u8] = &[10, 15, 20, 30];
const WARNS: &[&str] = &["mark", "none", "pulse"];
/// The longest name the corner shows
const NAME: usize = 22;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Prefs {
    /// device id -> the name you gave it
    pub names: BTreeMap<String, String>,
    /// device ids left out of the corner
    pub hidden: Vec<String>,
    /// low from this many percent down
    pub low: u8,
    /// when one is low: nothing | a mark in the corner | the mark and one pulse
    pub warn: String,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { names: BTreeMap::new(), hidden: Vec::new(), low: 15, warn: "mark".into() }
    }
}

impl Prefs {
    pub fn tidy(mut self) -> Prefs {
        for name in self.names.values_mut() {
            *name = name.trim().chars().take(NAME).collect();
        }
        self.names.retain(|_, name| !name.is_empty());
        if !LOWS.contains(&self.low) {
            self.low = Prefs::default().low;
        }
        self.warn = one_of(&self.warn, WARNS);
        self
    }
}

/// One device as its reader found it
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    /// the same each time it's connected
    pub id: String,
    /// what the device calls itself
    pub system: String,
    /// "mouse", "headset" ... ("" = not known)
    pub kind: &'static str,
    pub level: u8,
    /// it only says full, medium, low or empty
    pub rough: bool,
    pub charging: bool,
    /// how it's connected, for the page
    pub via: &'static str,
}

#[derive(Clone, Debug)]
struct Device {
    now: Reading,
    /// when that was read, ms since 1970
    at: u64,
    /// it answered the last time
    here: bool,
}

#[derive(Default)]
struct Run {
    on: bool,
    /// a thread is going
    going: bool,
    /// read now
    nudged: bool,
}

#[derive(Default)]
pub struct State {
    run: Mutex<Run>,
    bell: Condvar,
    /// None: not read yet
    list: Mutex<Option<Vec<Device>>>,
    /// a device was left alone for want of a Mac's permission
    shut_out: AtomicBool,
    /// low ones already pulsed for
    told: Mutex<BTreeSet<String>>,
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The tool was switched on or off
pub fn switch(app: &AppHandle, on: bool) {
    let state = &app.state::<Tools>().batteries;
    let start = {
        let mut run = state.run.lock().unwrap();
        (run.on, run.nudged) = (on, true);
        let start = on && !run.going;
        run.going |= on;
        start
    };
    state.bell.notify_all();
    if start {
        let app = app.clone();
        std::thread::spawn(move || watch(&app));
    }
    if !on {
        *state.list.lock().unwrap() = None;
        state.told.lock().unwrap().clear();
        leave_corner(app);
    }
}

fn nudge(app: &AppHandle) {
    let state = &app.state::<Tools>().batteries;
    state.run.lock().unwrap().nudged = true;
    state.bell.notify_all();
}

/// Off: its corner is empty again
fn leave_corner(app: &AppHandle) {
    let snapshot = {
        let host = app.state::<Host>();
        let mut s = host.settings.lock().unwrap();
        let before = s.hover.corners.len();
        s.hover.corners.retain(|_, thing| thing != "batteries");
        (s.hover.corners.len() != before).then(|| s.clone())
    };
    if let Some(s) = snapshot {
        settings::save(app, &s);
        host::emit_to_walls(app, "hover", s.hover);
    }
}

fn watch(app: &AppHandle) {
    let state = &app.state::<Tools>().batteries;
    let mut count = None;
    loop {
        {
            let mut run = state.run.lock().unwrap();
            if !run.on {
                run.going = false;
                return;
            }
            run.nudged = false;
        }
        let read = read_all(&state.shut_out);
        if !state.run.lock().unwrap().on {
            continue; // switched off meanwhile
        }
        let devices = {
            let mut list = state.list.lock().unwrap();
            let devices = merge(list.take().unwrap_or_default(), read, now_ms());
            *list = Some(devices.clone());
            devices
        };
        if count != Some(devices.len()) {
            count = Some(devices.len());
            crate::alog!("afterglow: batteries: {} device(s)", devices.len());
        }
        pulse(app, &devices);
        super::changed(app);
        let every = if !devices.is_empty() && devices.iter().all(|d| d.here) { EVERY } else { SOON };
        let run = state.run.lock().unwrap();
        drop(state.bell.wait_timeout_while(run, every, |r| r.on && !r.nudged).unwrap());
    }
}

/// Every reader's devices; one that two of them found is listed once (the
/// first, the most exact)
fn read_all(shut_out: &AtomicBool) -> Vec<Reading> {
    let (mut all, skipped) = super::batteries_logitech::read(allowed());
    shut_out.store(skipped, Ordering::Relaxed);
    #[cfg(windows)]
    all.extend(super::batteries_windows::read());
    #[cfg(target_os = "macos")]
    all.extend(super::batteries_macos::read());
    once(all)
}

fn once(all: Vec<Reading>) -> Vec<Reading> {
    let mut out: Vec<Reading> = Vec::new();
    for r in all {
        if !out.iter().any(|o| o.id == r.id || (o.via != r.via && o.system.eq_ignore_ascii_case(&r.system))) {
            out.push(r);
        }
    }
    out
}

/// May devices that are also a mouse or keyboard be opened? (a Mac asks first:
/// its Input Monitoring permission)
fn allowed() -> bool {
    #[cfg(target_os = "macos")]
    return super::batteries_macos::may_listen();
    #[cfg(not(target_os = "macos"))]
    true
}

/// What was read now, over what was known. Devices keep their order.
fn merge(mut known: Vec<Device>, read: Vec<Reading>, now: u64) -> Vec<Device> {
    for d in &mut known {
        d.here = false;
    }
    for r in read {
        let fresh = Device { now: r, at: now, here: true };
        match known.iter_mut().find(|d| d.now.id == fresh.now.id) {
            Some(d) => *d = fresh,
            None => known.push(fresh),
        }
    }
    known.retain(|d| now.saturating_sub(d.at) < KEEP);
    known
}

fn is_low(d: &Device, low: u8) -> bool {
    d.here && !d.now.charging && d.now.level <= low
}

/// A device that has just got low: one pulse, in amber (when chosen)
fn pulse(app: &AppHandle, devices: &[Device]) {
    let p = super::prefs(app).batteries;
    let new = newly_low(&mut app.state::<Tools>().batteries.told.lock().unwrap(), devices, &p);
    if new && p.warn == "pulse" {
        let sig = crate::signals::Signal { source: "batteries".into(), kind: "new".into(), count: None, colour: Some("#ffb340".into()), afterglow: Some(6.0), linger: Some(false) };
        let _ = crate::signals::handle_test(app, sig);
    }
}

/// Is one low that wasn't? Told once, and again only after it was charged
/// (a level wavers by a percent or two)
fn newly_low(told: &mut BTreeSet<String>, devices: &[Device], p: &Prefs) -> bool {
    let mut new = false;
    for d in devices.iter().filter(|d| d.here && !p.hidden.contains(&d.now.id)) {
        if is_low(d, p.low) {
            new |= told.insert(d.now.id.clone());
        } else if d.now.charging || d.now.level > p.low + 5 {
            told.remove(&d.now.id);
        }
    }
    new
}

/// "2 h ago" for a device that didn't answer, "" for one that did
fn ago(d: &Device, now: u64) -> String {
    let minutes = now.saturating_sub(d.at) / 60_000;
    match (d.here, minutes) {
        (true, _) => String::new(),
        (_, 0..60) => format!("{} min ago", minutes.max(1)),
        _ => format!("{} h ago", minutes / 60),
    }
}

/// Each device's name: yours, else what it is ("mouse"), or what it calls
/// itself where that isn't known or two are the same
fn names(devices: &[Device], p: &Prefs) -> Vec<String> {
    devices
        .iter()
        .map(|d| {
            let r = &d.now;
            if let Some(name) = p.names.get(&r.id) {
                return name.clone();
            }
            let alone = devices.iter().filter(|o| o.now.kind == r.kind).count() == 1;
            if !r.kind.is_empty() && alone { r.kind.into() } else { r.system.to_lowercase().chars().take(NAME).collect::<String>().trim().to_string() }
        })
        .collect()
}

/// One line of the corner
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Row {
    pub name: String,
    pub level: u8,
    pub rough: bool,
    pub charging: bool,
    pub low: bool,
    /// "" while it answers
    pub ago: String,
}

fn rows(devices: &[Device], p: &Prefs, now: u64) -> Vec<Row> {
    devices
        .iter()
        .zip(names(devices, p))
        .filter(|(d, _)| !p.hidden.contains(&d.now.id))
        .map(|(d, name)| Row { name, level: d.now.level, rough: d.now.rough, charging: d.now.charging, low: is_low(d, p.low), ago: ago(d, now) })
        .collect()
}

/// What the corner shows (hover.rs state_for): the lines, or why there are
/// none, and what a low one does
#[derive(Serialize, Clone, Debug, Default)]
pub struct Corner {
    pub list: Vec<Row>,
    pub status: &'static str,
    pub warn: String,
}

pub fn for_corner(app: &AppHandle) -> Corner {
    let all = super::prefs(app);
    if !all.is_on("batteries") {
        return Corner { status: "batteries is off", ..Corner::default() };
    }
    let list = app.state::<Tools>().batteries.list.lock().unwrap().clone();
    let status = if list.is_none() { "looking for devices" } else { "no wireless devices found" };
    Corner { list: rows(&list.unwrap_or_default(), &all.batteries, now_ms()), status, warn: all.batteries.warn }
}

/// For the sidebar: a low one by name, else how many there are
pub fn word(app: &AppHandle) -> String {
    let list = for_corner(app).list;
    match (list.iter().find(|r| r.low), list.len()) {
        (Some(r), _) => format!("{} {}%", r.name.chars().take(9).collect::<String>().trim(), r.level),
        (_, 0) => String::new(),
        (_, 1) => format!("{}%", list[0].level),
        (_, n) => format!("{n} devices"),
    }
}

/// For its page: every device, hidden ones too
pub fn state(app: &AppHandle) -> Value {
    let p = super::prefs(app).batteries;
    let corner = {
        let host = app.state::<Host>();
        let s = host.settings.lock().unwrap();
        s.hover.corners.iter().find(|(_, thing)| *thing == "batteries").map(|(c, _)| c.clone())
    };
    let list = app.state::<Tools>().batteries.list.lock().unwrap().clone();
    let found = list.is_some();
    let list = list.unwrap_or_default();
    let now = now_ms();
    let devices: Vec<Value> = list
        .iter()
        .zip(names(&list, &p))
        .map(|(d, name)| {
            json!({ "id": d.now.id, "system": d.now.system, "name": name, "level": d.now.level, "rough": d.now.rough, "charging": d.now.charging, "low": is_low(d, p.low), "ago": ago(d, now), "via": d.now.via })
        })
        .collect();
    json!({ "found": found, "devices": devices, "corner": corner, "ask": app.state::<Tools>().batteries.shut_out.load(Ordering::Relaxed) })
}

/// The page's buttons: read again; a Mac's permission
pub fn act(app: &AppHandle, what: &str) -> Result<Value, String> {
    match what {
        "read" => {}
        #[cfg(target_os = "macos")]
        "allow" => super::batteries_macos::ask_to_listen(),
        _ => return Err(format!("batteries can't {what}")),
    }
    nudge(app);
    Ok(Value::Null)
}

/// What a device is, from its name (Bluetooth doesn't always say)
pub fn kind_of(name: &str) -> &'static str {
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    // (order matters: "headphones" has "phone" in it)
    if has(&["airpods", "buds", "earbuds"]) {
        "earbuds"
    } else if has(&["headphone", "headset"]) {
        "headset"
    } else if has(&["mouse"]) {
        "mouse"
    } else if has(&["keyboard"]) {
        "keyboard"
    } else if has(&["trackpad", "touchpad"]) {
        "trackpad"
    } else if has(&["controller", "gamepad", "dualsense", "dualshock", "joy-con"]) {
        "controller"
    } else if has(&["speaker"]) {
        "speaker"
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(id: &str, kind: &'static str, level: u8) -> Reading {
        Reading { id: id.into(), system: format!("Device {id}"), kind, level, rough: false, charging: false, via: "Bluetooth" }
    }

    #[test]
    fn a_device_that_sleeps_keeps_its_level_for_a_day() {
        let hour = 3_600_000;
        let known = merge(vec![], vec![reading("a", "mouse", 66), reading("b", "headset", 40)], 0);
        let later = merge(known, vec![reading("b", "headset", 38)], 2 * hour);
        assert_eq!(later.iter().map(|d| (d.now.level, d.here)).collect::<Vec<_>>(), [(66, false), (38, true)]);
        assert_eq!((ago(&later[0], 2 * hour), ago(&later[1], 2 * hour)), ("2 h ago".into(), String::new()));
        // back again: the same line
        let back = merge(later.clone(), vec![reading("a", "mouse", 65)], 3 * hour);
        assert_eq!((back.len(), back[0].now.level, back[0].here), (2, 65, true));
        assert_eq!(merge(later, vec![], 25 * hour).len(), 1);
    }

    #[test]
    fn a_low_one_is_told_once_until_its_charged() {
        let p = Prefs::default();
        let mut told = BTreeSet::new();
        let mut at = |level: u8, charging: bool| {
            let mut d = merge(vec![], vec![reading("a", "mouse", level)], 0);
            d[0].now.charging = charging;
            newly_low(&mut told, &d, &p)
        };
        assert!(!at(16, false));
        assert!(at(15, false));
        assert!(!at(14, false) && !at(16, false) && !at(15, false), "a level that wavers");
        assert!(!at(14, true));
        assert!(at(12, false), "low again after charging");
    }

    #[test]
    fn asleep_or_charging_is_not_low() {
        let mut d = merge(vec![], vec![reading("a", "mouse", 9)], 0);
        assert!(is_low(&d[0], 15));
        d[0].now.charging = true;
        assert!(!is_low(&d[0], 15));
        let d = merge(merge(vec![], vec![reading("a", "mouse", 9)], 0), vec![], 60_000);
        assert!(!is_low(&d[0], 15));
    }

    #[test]
    fn names_say_what_it_is_until_two_are_the_same() {
        let mut p = Prefs::default();
        let one = merge(vec![], vec![reading("a", "mouse", 9), reading("b", "", 9)], 0);
        assert_eq!(names(&one, &p), ["mouse", "device b"]);
        let two = merge(one, vec![reading("c", "mouse", 9)], 0);
        assert_eq!(names(&two, &p), ["device a", "device b", "device c"]);
        p.names.insert("a".into(), "desk".into());
        p.hidden.push("b".into());
        assert_eq!(rows(&two, &p, 0).iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["desk", "device c"]);
    }

    #[test]
    fn found_two_ways_is_one_device() {
        let by_receiver = Reading { via: "Logitech", ..reading("logi:1", "mouse", 66) };
        let by_bluetooth = Reading { system: "DEVICE LOGI:1".into(), ..reading("bt:1", "", 70) };
        assert_eq!(once(vec![by_receiver.clone(), by_bluetooth]), [by_receiver]);
        // two of the same model stay two
        let twin = |id: &str| Reading { system: "WH-1000".into(), ..reading(id, "headset", 50) };
        assert_eq!(once(vec![twin("bt:1"), twin("bt:2")]).len(), 2);
    }

    #[test]
    fn unknown_choices_go_back() {
        let p = Prefs { low: 99, warn: "siren".into(), names: BTreeMap::from([("a".into(), "  ".into()), ("b".into(), " desk ".into())]), ..Prefs::default() }.tidy();
        assert_eq!((p.low, p.warn.as_str()), (15, "mark"));
        assert_eq!(p.names, BTreeMap::from([("b".to_string(), "desk".to_string())]));
    }

    #[test]
    fn kinds_from_names() {
        assert_eq!(["Sam's AirPods Pro", "WH Headphones", "Magic Trackpad", "DualSense Wireless Controller", "Pixel 9"].map(kind_of), ["earbuds", "headset", "trackpad", "controller", ""]);
    }

    /// This computer's devices: cargo test --lib live_batteries -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_batteries() {
        let began = std::time::Instant::now();
        let (mut all, skipped) = super::super::batteries_logitech::read(allowed());
        println!("logitech: {all:?}, left alone: {skipped}, in {:?}", began.elapsed());
        let began = std::time::Instant::now();
        #[cfg(windows)]
        all.extend(super::super::batteries_windows::read());
        #[cfg(target_os = "macos")]
        all.extend(super::super::batteries_macos::read());
        println!("all: {:?}, the rest in {:?}", once(all), began.elapsed());
    }
}
