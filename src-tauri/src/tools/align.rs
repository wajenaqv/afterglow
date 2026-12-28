// Align monitors: one line of characters across all of them, on the wallpaper.
// Monitors of different sizes don't line up by themselves, so the cursor
// jumps when it crosses. Move a monitor's half of the line until it runs
// straight on from monitor 1's on your desk, save, and the system knows where
// that monitor stands: its own layout (the one in its display settings), to
// the pixel (a Mac: to the point). Nothing else is touched, and switching the tool off puts back the
// layout from before the first save.
//
// Monitor 1's half stays at its middle. The others' start where Windows
// thinks they stand, and the line glows brighter while all of it is saved.
// Only monitors beside monitor 1 have a half; one above or below can't.

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use super::screens::{self, Screen};
use super::Tools;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Prefs {
    /// draw the line
    pub line: bool,
    // what the page doesn't change:
    /// the system's layout before the first save: each display's name and place (its px, a Mac's points)
    pub before: Vec<(String, i32, i32)>,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { line: true, before: vec![] }
    }
}

impl Prefs {
    pub fn tidy(self) -> Prefs {
        self
    }
    pub fn keep(self, old: &Prefs) -> Prefs {
        Prefs { before: old.before.clone(), ..self }
    }
}

/// Where the line crosses each monitor that was moved, px from its top, by
/// the monitor's own place (x, y): once Windows moves one, it starts afresh
#[derive(Default)]
pub struct State {
    rows: Mutex<BTreeMap<(i32, i32), i32>>,
    /// the monitor whose half the mouse holds, and how far from its middle
    held: Mutex<Option<((i32, i32), i32)>>,
}

/// Beside the main monitor, not above or below it?
fn beside(main: &Screen, s: &Screen) -> bool {
    s.x >= main.x + main.w as i32 || s.x + s.w as i32 <= main.x
}

/// Where Windows thinks the main monitor's line crosses another
fn row_now(main: &Screen, s: &Screen) -> i32 {
    (main.y + main.h as i32 / 2 - s.y).clamp(0, s.h as i32 - 1)
}

/// The top another monitor gets when the line crosses it at `row`
fn top_for(main: &Screen, row: i32) -> i32 {
    main.y + main.h as i32 / 2 - row
}

struct Half {
    screen: Screen,
    row: i32,
    /// where Windows has it
    was: i32,
}

/// The other monitors' halves, by their number from 1
fn halves(app: &AppHandle, list: &[Screen]) -> Vec<(usize, Half)> {
    let Some(main) = list.first() else { return vec![] };
    let rows = app.state::<Tools>().align.rows.lock().unwrap().clone();
    let of = |s: &Screen| {
        let was = row_now(main, s);
        Half { screen: *s, row: rows.get(&(s.x, s.y)).copied().unwrap_or(was), was }
    };
    list.iter().enumerate().skip(1).filter(|(_, s)| beside(main, s)).map(|(i, s)| (i + 1, of(s))).collect()
}

/// Windows already has it so (a pixel can't be nudged away by rounding)
fn all_saved(main: &Screen, halves: &[(usize, Half)]) -> bool {
    halves.iter().all(|(_, h)| top_for(main, h.row) == h.screen.y)
}

/// Tell the wallpapers where the line goes: px from the top, for each of the
/// walls' monitors
pub fn draw(app: &AppHandle) {
    crate::nativewall::event("align", event(app));
}

pub fn event(app: &AppHandle) -> Value {
    let p = super::prefs(app);
    if !p.is_on("align") || !p.align.line {
        return json!({ "on": false });
    }
    let list = screens::all(app);
    let halves = halves(app, &list);
    let Some(main) = list.first().filter(|_| !halves.is_empty()) else { return json!({ "on": false }) };
    let rows: Vec<Option<i32>> = crate::host::screens_now(app)
        .iter()
        .map(|w| {
            // (px of that wall's own monitor)
            let own = |s: &Screen, row: i32| (row as f64 * s.real).round() as i32;
            if (w.0, w.1) == main.place {
                return Some(own(main, main.h as i32 / 2));
            }
            halves.iter().find(|(_, h)| h.screen.place == (w.0, w.1)).map(|(_, h)| own(&h.screen, h.row))
        })
        .collect();
    json!({ "on": true, "rows": rows, "lined": all_saved(main, &halves) })
}

pub fn switch(app: &AppHandle, on: bool) {
    if !on {
        put_back(app);
        app.state::<Tools>().align.rows.lock().unwrap().clear();
    }
    draw(app);
}

/// The layout from before the first save
fn put_back(app: &AppHandle) {
    let before = super::prefs(app).align.before;
    if before.is_empty() {
        return;
    }
    match place(&before) {
        Ok(()) => crate::alog!("afterglow: align: the layout from before is back"),
        Err(e) => crate::alog!("afterglow: align: {e}"),
    }
    super::change(app, |p| p.align.before.clear());
}

/// The nearest multiple of `u`
fn whole(v: i32, u: i32) -> i32 {
    let u = u.max(1);
    (v + u / 2).div_euclid(u) * u
}

fn move_to(app: &AppHandle, s: &Screen, row: i32) {
    // (a Mac puts screens on whole points: so many px of ours at a time)
    let u = screens::unit(app) as i32;
    let row = row.clamp(0, s.h as i32 - 1);
    let mid = screens::all(app).first().map_or(0, |main| main.y + main.h as i32 / 2);
    let row = mid - whole(mid - row, u);
    app.state::<Tools>().align.rows.lock().unwrap().insert((s.x, s.y), row);
    draw(app);
}

/// The mouse on the bare desktop: take hold of a half and move it
pub fn cursor(app: &AppHandle, at: (f64, f64), down: bool) {
    let tools = app.state::<Tools>();
    let mut held = tools.align.held.lock().unwrap();
    if !down {
        if held.take().is_some() {
            super::changed(app);
        }
        return;
    }
    let list = screens::all(app);
    match *held {
        Some((place, off)) => {
            if let Some(s) = list.iter().find(|s| (s.x, s.y) == place) {
                move_to(app, s, at.1 as i32 - s.y - off);
            }
        }
        None if screens::desktop_at(app, at) => {
            let halves = halves(app, &list);
            let near = halves.iter().find(|(_, h)| h.screen.has(at) && (at.1 as i32 - h.screen.y - h.row).abs() < (14.0 * h.screen.scale) as i32);
            // (`place` 0: a press elsewhere holds nothing until it's let go)
            *held = near.map(|(_, h)| ((h.screen.x, h.screen.y), at.1 as i32 - h.screen.y - h.row));
        }
        None => {}
    }
}

pub fn act(app: &AppHandle, what: &str, v: &Value) -> Result<Value, String> {
    let list = screens::all(app);
    match what {
        // { n: which monitor, by: px (down is positive) }
        "move" => {
            let n = v["n"].as_u64().unwrap_or(2) as usize;
            let halves = halves(app, &list);
            let (_, h) = halves.iter().find(|(i, _)| *i == n).ok_or("no such monitor")?;
            move_to(app, &h.screen, h.row + v["by"].as_i64().unwrap_or(0) as i32 * screens::unit(app) as i32);
        }
        "save" => save(app, &list)?,
        "back" => {
            put_back(app);
            app.state::<Tools>().align.rows.lock().unwrap().clear();
            draw(app);
        }
        _ => return Err(format!("align can't {what}")),
    }
    Ok(Value::Null)
}

fn save(app: &AppHandle, list: &[Screen]) -> Result<(), String> {
    let halves = halves(app, list);
    let main = list.first().ok_or("no monitor")?;
    let now = layout();
    let mut want = now.clone();
    let u = screens::unit(app);
    let theirs = |v: i32| (v as f64 / u).round() as i32;
    for (_, h) in &halves {
        if let Some(d) = want.iter_mut().find(|d| (d.1, d.2) == (theirs(h.screen.x), theirs(h.screen.y))) {
            d.2 = theirs(top_for(main, h.row));
        }
    }
    if want == now {
        return Ok(());
    }
    place(&want)?;
    super::change(app, |p| {
        if p.align.before.is_empty() {
            p.align.before = now;
        }
    });
    app.state::<Tools>().align.rows.lock().unwrap().clear();
    crate::alog!("afterglow: align: saved");
    draw(app);
    Ok(())
}

/// The sidebar's list: "saved"
pub fn word(app: &AppHandle) -> String {
    let list = screens::all(app);
    let halves = halves(app, &list);
    match list.first() {
        Some(main) if !halves.is_empty() && !all_saved(main, &halves) => "not saved yet",
        _ if !super::prefs(app).align.before.is_empty() => "saved",
        _ => "",
    }
    .into()
}

pub fn state(app: &AppHandle) -> Value {
    let list = screens::all(app);
    let halves = halves(app, &list);
    let Some(main) = list.first() else { return Value::Null };
    let u = screens::unit(app);
    let others: Vec<Value> = halves
        .iter()
        // how many px (a Mac: points) higher than monitor 1's top it would stand
        .map(|(n, h)| json!({ "n": n, "size": format!("{} × {}", h.screen.size.0, h.screen.size.1), "row": h.row, "moved": h.row != h.was, "top": ((top_for(main, h.row) - main.y) as f64 / u).round() as i32 }))
        .collect();
    json!({ "monitors": list.len(), "others": others, "saved": all_saved(main, &halves), "changed": !super::prefs(app).align.before.is_empty() })
}

/// Every display showing a desktop: its name for Windows, and where it is
#[cfg(windows)]
fn layout() -> Vec<(String, i32, i32)> {
    use windows::Win32::Graphics::Gdi::{DEVMODEW, DISPLAY_DEVICE_ATTACHED_TO_DESKTOP, DISPLAY_DEVICEW, ENUM_CURRENT_SETTINGS, EnumDisplayDevicesW, EnumDisplaySettingsW};
    use windows::core::PCWSTR;
    let mut found = Vec::new();
    for i in 0..32 {
        let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        if !unsafe { EnumDisplayDevicesW(PCWSTR::null(), i, &mut d, 0) }.as_bool() {
            break;
        }
        let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        if d.StateFlags.contains(DISPLAY_DEVICE_ATTACHED_TO_DESKTOP) && unsafe { EnumDisplaySettingsW(PCWSTR(d.DeviceName.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode) }.as_bool() {
            let end = d.DeviceName.iter().position(|c| *c == 0).unwrap_or(32);
            let at = unsafe { mode.Anonymous1.Anonymous2.dmPosition };
            found.push((String::from_utf16_lossy(&d.DeviceName[..end]), at.x, at.y));
        }
    }
    found
}

/// Put the displays there, for good, all at once
#[cfg(windows)]
fn place(want: &[(String, i32, i32)]) -> Result<(), String> {
    use windows::Win32::Foundation::POINTL;
    use windows::Win32::Graphics::Gdi::{CDS_NORESET, CDS_TYPE, CDS_UPDATEREGISTRY, ChangeDisplaySettingsExW, DEVMODEW, DISP_CHANGE_SUCCESSFUL, DM_POSITION};
    use windows::core::{HSTRING, PCWSTR};
    let now = layout();
    for (name, x, y) in want {
        // (a display that's gone since, or stands there already)
        if !now.iter().any(|n| n.0 == *name && (n.1, n.2) != (*x, *y)) {
            continue;
        }
        let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, dmFields: DM_POSITION, ..Default::default() };
        mode.Anonymous1.Anonymous2.dmPosition = POINTL { x: *x, y: *y };
        let done = unsafe { ChangeDisplaySettingsExW(PCWSTR(HSTRING::from(name).as_ptr()), Some(&mode), None, CDS_UPDATEREGISTRY | CDS_NORESET, None) };
        if done != DISP_CHANGE_SUCCESSFUL {
            return Err(format!("Windows didn't take the layout ({})", done.0));
        }
    }
    match unsafe { ChangeDisplaySettingsExW(PCWSTR::null(), None, None, CDS_TYPE(0), None) } {
        DISP_CHANGE_SUCCESSFUL => Ok(()),
        e => Err(format!("Windows didn't take the layout ({})", e.0)),
    }
}

#[cfg(target_os = "macos")]
use super::macos::{layout, place};

#[cfg(not(any(windows, target_os = "macos")))]
fn layout() -> Vec<(String, i32, i32)> {
    Vec::new()
}
#[cfg(not(any(windows, target_os = "macos")))]
fn place(_want: &[(String, i32, i32)]) -> Result<(), String> {
    Err("not on this system yet".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(x: i32, y: i32, w: u32, h: u32) -> Screen {
        Screen { x, y, w, h, scale: 1.0, area: (x, y, w, h), place: (x, y), size: (w, h), real: 1.0 }
    }

    #[test]
    fn where_the_line_meets_the_cursor_crosses() {
        let main = s(0, 0, 2560, 1440);
        let second = s(2560, -240, 1080, 1920);
        // Windows' line crosses it at 960; on the desk it's 40 px further down
        assert_eq!(row_now(&main, &second), 960);
        let top = top_for(&main, 1000);
        assert_eq!(top, -280);
        // then the middle of monitor 1 and that row are the same height
        assert_eq!(row_now(&main, &s(2560, top, 1080, 1920)), 1000);
    }

    #[test]
    fn a_monitor_out_of_reach_still_gets_a_line() {
        let main = s(0, 0, 2560, 1440);
        assert_eq!(row_now(&main, &s(2560, 1300, 1920, 1080)), 0);
        assert!(beside(&main, &s(-1920, 0, 1920, 1080)) && !beside(&main, &s(300, 1440, 1920, 1080)));
    }

    #[test]
    fn a_macs_screens_stand_on_whole_points() {
        assert_eq!([-201, -200, -199, 3, 4].map(|v| whole(v, 2)), [-200, -200, -198, 4, 4]);
        assert_eq!(whole(-281, 1), -281);
    }

    /// This PC's layout: `cargo test --lib live_layout -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_layout() {
        println!("{:?}", layout());
    }
}
