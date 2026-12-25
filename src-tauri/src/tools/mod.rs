// The tools (Settings → tools, and the panel by the tray icon): small things
// for the computer, each switched on by itself.
//
//   align.rs     one line across the monitors, to line them up
//   ../awake.rs  keep the computer awake
//   batteries.rs how full your wireless devices are, for a corner
//                (batteries_logitech.rs, _windows.rs and _macos.rs read them)
//   find.rs      a light closes in on the cursor (Ctrl twice, a shake)
//   focus.rs     focus rounds and breaks, and the plain timer
//   icons.rs     the desktop's icons hidden until you need them
//   monitors.rs  brightness and the monitors' other settings, and night
//                (ddc.rs talks to them, vcp.rs knows the settings, sun.rs when
//                it gets dark)
//   screentests.rs  plain pictures that show what a monitor gets wrong
//   sound.rs     where sound plays, app by app
//   colour.rs    pick a colour from the screen (in the panel only)
//   panel.rs     the panel by the tray icon
//   line.rs      what you can type in it ("focus 25", "sound desk")
//   screens.rs   the monitors, in one order for every tool
//   glass.rs     the see-through windows the tools draw in
//
// A tool that changes something on the computer itself (CHANGES) starts off,
// and switching it off puts back what was there. An off tool does nothing at
// all: no thread of its own, no keys, no place in the panel. Quitting
// AfterGlow puts back what only lasts while it runs (`stop`).
//
// Every tool is on Windows and on a Mac; what each asks of its system is in the
// files named after it (macos.rs, ddc_macos.rs, sound_macos.rs, and
// ddc.rs, sound_windows.rs). Only an output per app (sound.rs) is Windows' alone.

pub mod align;
pub mod batteries;
mod batteries_logitech;
#[cfg(target_os = "macos")]
mod batteries_macos;
#[cfg(windows)]
mod batteries_windows;
pub mod colour;
#[cfg(windows)]
mod ddc;
#[cfg(target_os = "macos")]
#[path = "ddc_macos.rs"]
mod ddc;
pub mod find;
pub mod focus;
pub mod glass;
pub mod icons;
pub mod line;
#[cfg(target_os = "macos")]
mod macos;
pub mod monitors;
pub mod panel;
pub mod screens;
pub mod screentests;
pub mod sound;
#[cfg(target_os = "macos")]
mod sound_macos;
#[cfg(windows)]
mod sound_windows;
mod sun;
mod vcp;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

use crate::host::Host;
use crate::settings;

/// The tools with a page and a switch, A to Z. The ids are the page's name in
/// Settings (letters only: tray.rs show_settings_on).
pub const IDS: &[&str] = &["align", "awake", "batteries", "find", "focus", "icons", "monitors", "tests", "sound"];
/// The ones that change something on the computer itself
const CHANGES: &[&str] = &["align", "awake", "icons", "monitors", "sound"];
/// The key that opens the panel, unless another is chosen
const PANEL_KEY: &str = "Ctrl+Alt+KeyT";

/// Saved in settings.json (`tools`)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Prefs {
    /// Which are switched on; one left out is as a new install has it
    pub on: BTreeMap<String, bool>,
    /// The key that opens the panel ("" = none)
    pub panel_key: String,
    pub align: align::Prefs,
    pub batteries: batteries::Prefs,
    pub find: find::Prefs,
    pub focus: focus::Prefs,
    pub icons: icons::Prefs,
    pub monitors: monitors::Prefs,
    pub tests: screentests::Prefs,
    pub sound: sound::Prefs,
    pub colour: colour::Prefs,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            on: BTreeMap::new(),
            panel_key: PANEL_KEY.into(),
            align: Default::default(),
            batteries: Default::default(),
            find: Default::default(),
            focus: Default::default(),
            icons: Default::default(),
            monitors: Default::default(),
            tests: Default::default(),
            sound: Default::default(),
            colour: Default::default(),
        }
    }
}

impl Prefs {
    /// A settings file from before there were tools: keep awake was simply
    /// there, so it stays on for everyone who had it
    pub fn before_tools() -> Prefs {
        Prefs { on: BTreeMap::from([("awake".to_string(), true)]), ..Prefs::default() }
    }

    pub fn is_on(&self, id: &str) -> bool {
        self.on.get(id).copied().unwrap_or(matches!(id, "find" | "focus"))
    }

    /// Anything unknown goes back to its default
    pub fn tidy(mut self) -> Prefs {
        self.on.retain(|id, _| IDS.contains(&id.as_str()));
        self.panel_key = keys_or(&self.panel_key, PANEL_KEY);
        self.align = self.align.tidy();
        self.batteries = self.batteries.tidy();
        self.find = self.find.tidy();
        self.focus = self.focus.tidy();
        self.icons = self.icons.tidy();
        self.monitors = self.monitors.tidy();
        self.tests = self.tests.tidy();
        self.sound = self.sound.tidy();
        self.colour = self.colour.tidy();
        self
    }
}

/// `v` if it's one of `choices`, else the first
pub(crate) fn one_of(v: &str, choices: &[&str]) -> String {
    if choices.contains(&v) { v } else { choices[0] }.to_string()
}

/// Keys that can't be a shortcut become the default ones ("" stays: none)
pub(crate) fn keys_or(keys: &str, default: &str) -> String {
    if keys.is_empty() || crate::shortcuts::parse(keys).is_ok() { keys } else { default }.to_string()
}

/// The tools' settings now
pub fn prefs(app: &AppHandle) -> Prefs {
    app.state::<Host>().settings.lock().unwrap().tools.clone()
}

pub fn is_on(app: &AppHandle, id: &str) -> bool {
    app.state::<Host>().settings.lock().unwrap().tools.is_on(id)
}

/// Change the tools' settings and save them
pub fn change(app: &AppHandle, f: impl FnOnce(&mut Prefs)) {
    let snapshot = {
        let host = app.state::<Host>();
        let mut s = host.settings.lock().unwrap();
        f(&mut s.tools);
        s.clone()
    };
    settings::save(app, &snapshot);
    changed(app);
}

/// Something the panel or Settings shows has changed: both look again
pub fn changed(app: &AppHandle) {
    let _ = app.emit("tools", ());
}

/// Everything the tools keep while AfterGlow runs (Tauri's `manage`)
#[derive(Default)]
pub struct Tools {
    pub glass: glass::Panes,
    pub align: align::State,
    pub batteries: batteries::State,
    pub colour: colour::State,
    pub find: find::State,
    pub focus: focus::State,
    pub icons: icons::State,
    pub monitors: monitors::State,
    pub panel: panel::State,
    pub sound: sound::State,
    pub tests: screentests::State,
}

/// At start: the tools that are on
pub fn start(app: &AppHandle) {
    focus::start(app);
    let p = prefs(app);
    for id in IDS {
        if p.is_on(id) {
            switched(app, id, true);
        }
    }
    crate::shortcuts::sync_tools(app);
}

/// On quit: put back what only lasts while AfterGlow runs
pub fn stop(app: &AppHandle) {
    let p = prefs(app);
    if p.is_on("icons") {
        icons::show(true);
    }
    if p.is_on("monitors") {
        monitors::quit(app);
    }
    glass::close(app);
}

/// A tool was switched on or off (or AfterGlow starts with it on)
fn switched(app: &AppHandle, id: &str, on: bool) {
    match id {
        "align" => align::switch(app, on),
        "awake" => crate::awake::tool(app, on),
        "batteries" => batteries::switch(app, on),
        "focus" if !on => focus::stop(app),
        "icons" => icons::switch(app, on),
        "monitors" => monitors::switch(app, on),
        "sound" => sound::switch(app, on),
        "tests" if !on => screentests::end(app),
        _ => {}
    }
}

/// Each look of the host's cursor loop (30 a second): where the cursor is
/// (the host's px, a Mac's points), and whether the main button is down
pub fn cursor(app: &AppHandle, at: (f64, f64), down: bool) {
    // (one short lock: most people have at most one of these on)
    let (align, find, icons) = {
        let host = app.state::<Host>();
        let s = host.settings.lock().unwrap();
        (s.tools.is_on("align") && s.tools.align.line, s.tools.is_on("find").then(|| s.tools.find.clone()), s.tools.is_on("icons").then(|| s.tools.icons.clone()))
    };
    if !align && find.is_none() && icons.is_none() {
        return;
    }
    let at = screens::from_host(app, at);
    if align {
        align::cursor(app, at, down);
    }
    if let Some(p) = find {
        find::cursor(app, &p, at, down);
    }
    if let Some(p) = icons {
        icons::cursor(app, &p, at, down);
    }
}

// ---- Settings and the panel ----

/// What a tool is doing, in a word or two for the sidebar, and whether it is
/// happening right now
fn word(app: &AppHandle, id: &str) -> (String, bool) {
    match id {
        "align" => (align::word(app), false),
        "awake" => (crate::awake::word(app), true),
        "batteries" => (batteries::word(app), false),
        "focus" => focus::word(app),
        "icons" => (if icons::showing() { "showing" } else { "hidden" }.into(), false),
        "monitors" => (monitors::word(app), false),
        "tests" => screentests::word(app),
        "sound" => (sound::word(app), false),
        _ => (String::new(), false),
    }
}

/// What the sidebar, the list of tools and the status bar show
#[tauri::command(async)]
pub fn tools_state(app: AppHandle) -> Value {
    let p = prefs(&app);
    let list: Vec<Value> = IDS
        .iter()
        .map(|id| {
            let (text, live) = if p.is_on(id) { word(&app, id) } else { Default::default() };
            json!({ "id": id, "on": p.is_on(id), "changes": CHANGES.contains(id), "text": text, "live": live })
        })
        .collect();
    json!({ "list": list, "bar": focus::bar(&app), "panel_key": p.panel_key, "panel_taken": crate::shortcuts::taken(&app).contains(&"panel"), "mac": cfg!(target_os = "macos") })
}

/// One tool's page: its settings, and how it is now
#[tauri::command(async)]
pub fn tool_state(app: AppHandle, id: String) -> Result<Value, String> {
    let p = prefs(&app);
    let (prefs, now) = match id.as_str() {
        "align" => (json!(p.align), align::state(&app)),
        "batteries" => (json!(p.batteries), batteries::state(&app)),
        "find" => (json!(p.find), Value::Null),
        "focus" => (json!(p.focus), focus::state(&app)),
        "icons" => (json!(p.icons), json!({ "showing": icons::showing() })),
        "monitors" => (json!(p.monitors), monitors::state(&app)),
        "tests" => (json!(p.tests), screentests::state(&app)),
        "sound" => (json!(p.sound), sound::state(&app)),
        "awake" => (Value::Null, Value::Null),
        _ => return Err(format!("no tool called {id}")),
    };
    Ok(json!({ "id": id, "on": p.is_on(&id), "changes": CHANGES.contains(&id.as_str()), "prefs": prefs, "now": now, "taken": crate::shortcuts::taken(&app) }))
}

/// Switch a tool on or off
#[tauri::command(async)]
pub fn set_tool(app: AppHandle, id: String, on: bool) -> Result<(), String> {
    let Some(id) = IDS.iter().copied().find(|t| *t == id) else { return Err(format!("no tool called {id}")) };
    if is_on(&app, id) == on {
        return Ok(());
    }
    crate::alog!("afterglow: tool {id} {}", if on { "on" } else { "off" });
    change(&app, |p| {
        p.on.insert(id.to_string(), on);
    });
    switched(&app, id, on);
    crate::shortcuts::sync_tools(&app);
    changed(&app);
    Ok(())
}

fn read<T: serde::de::DeserializeOwned>(v: Value) -> Result<T, String> {
    serde_json::from_value(v).map_err(|e| e.to_string())
}

/// Save one tool's settings, as its page has them. Parts a page only shows
/// (what was there before a tool was switched on) are kept as saved.
#[tauri::command(async)]
pub fn set_tool_prefs(app: AppHandle, id: String, prefs: Value) -> Result<(), String> {
    match id.as_str() {
        "align" => {
            let new: align::Prefs = read(prefs)?;
            change(&app, |p| p.align = new.keep(&p.align).tidy());
            align::draw(&app);
        }
        "batteries" => {
            let new: batteries::Prefs = read(prefs)?;
            change(&app, |p| p.batteries = new.tidy());
        }
        "find" => {
            let new: find::Prefs = read(prefs)?;
            change(&app, |p| p.find = new.tidy());
        }
        "focus" => {
            let new: focus::Prefs = read(prefs)?;
            change(&app, |p| p.focus = new.tidy());
            focus::told(&app);
        }
        "icons" => {
            let new: icons::Prefs = read(prefs)?;
            change(&app, |p| p.icons = new.tidy());
        }
        "monitors" => {
            let new: monitors::Prefs = read(prefs)?;
            change(&app, |p| p.monitors = new.keep(&p.monitors).tidy());
            monitors::nudge(&app);
        }
        "tests" => {
            let new: screentests::Prefs = read(prefs)?;
            change(&app, |p| p.tests = new.tidy());
        }
        "sound" => {
            let new: sound::Prefs = read(prefs)?;
            change(&app, |p| p.sound = new.keep(&p.sound).tidy());
            sound::told(&app);
        }
        "panel" => {
            let key: String = read(prefs)?;
            change(&app, |p| p.panel_key = keys_or(&key, PANEL_KEY));
        }
        _ => return Err(format!("no settings for {id}")),
    }
    crate::shortcuts::sync_tools(&app);
    Ok(())
}

/// A button on a tool's page. What each takes is in its own file.
#[tauri::command(async)]
pub fn tool_do(app: AppHandle, id: String, what: String, value: Option<Value>) -> Result<Value, String> {
    let value = value.unwrap_or(Value::Null);
    if !is_on(&app, &id) {
        return Err("that tool is off".into());
    }
    let done = match id.as_str() {
        "align" => align::act(&app, &what, &value),
        "batteries" => batteries::act(&app, &what),
        "find" => {
            find::here(&app);
            Ok(Value::Null)
        }
        "focus" => focus::act(&app, &what),
        "monitors" => monitors::act(&app, &what, &value),
        "tests" => screentests::act(&app, &what),
        "sound" => sound::act(&app, &what, &value),
        "icons" => {
            icons::toggle(&app);
            Ok(Value::Null)
        }
        _ => Err(format!("nothing to do for {id}")),
    };
    changed(&app);
    done
}

/// A key of a tool was pressed (shortcuts.rs), or let go
pub fn key(app: &AppHandle, which: &str, pressed: bool) {
    match (which, pressed) {
        ("sound", p) => sound::key(app, p),
        ("panel", true) => panel::toggle(app, None),
        ("focus", true) => focus::key(app),
        ("icons", true) => icons::bring(app),
        ("brighter", true) => monitors::step(app, 1),
        ("dimmer", true) => monitors::step(app, -1),
        _ => {}
    }
}

/// The keys the tools want now: (which, keys), only those of tools that are on
pub fn keys(p: &Prefs) -> Vec<(&'static str, String)> {
    let mut keys = vec![("panel", p.panel_key.clone())];
    if p.is_on("focus") {
        keys.push(("focus", p.focus.key.clone()));
    }
    if p.is_on("icons") && p.icons.back == "key" {
        keys.push(("icons", p.icons.key.clone()));
    }
    if p.is_on("monitors") {
        keys.push(("brighter", p.monitors.brighter.clone()));
        keys.push(("dimmer", p.monitors.dimmer.clone()));
    }
    if p.is_on("sound") {
        keys.push(("sound", p.sound.key.clone()));
    }
    keys.retain(|(_, k)| !k.is_empty());
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_changes_the_computer_starts_off() {
        let p = Prefs::default();
        for id in CHANGES.iter().chain(&["batteries", "tests"]) {
            assert!(!p.is_on(id), "{id} is on in a new install");
        }
        assert!(p.is_on("focus") && p.is_on("find"));
    }

    #[test]
    fn keep_awake_stays_for_people_who_had_it() {
        let old: settings::Settings = serde_json::from_str(r#"{"wallpaper":"pond"}"#).unwrap();
        assert!(old.tools.is_on("awake") && !old.tools.is_on("sound"));
        // but a new install, or a file saved since, says for itself
        assert!(!settings::Settings::default().tools.is_on("awake"));
        let off: settings::Settings = serde_json::from_str(r#"{"tools":{"on":{"awake":false}}}"#).unwrap();
        assert!(!off.tools.is_on("awake"));
    }

    #[test]
    fn only_tools_that_are_on_take_keys() {
        let mut p = Prefs::default();
        let which = |p: &Prefs| keys(p).iter().map(|(w, _)| *w).collect::<Vec<_>>();
        assert_eq!(which(&p), ["panel", "focus"]);
        p.on.insert("focus".into(), false);
        p.panel_key.clear();
        assert!(which(&p).is_empty());
    }

    #[test]
    fn unknown_choices_go_back() {
        let mut p = Prefs::default();
        p.on.insert("teleport".into(), true);
        p.find.look = "lasers".into();
        p.focus.minutes = 0;
        p.panel_key = "KeyP".into();
        let p = p.tidy();
        assert!(p.on.is_empty());
        assert_eq!((p.find.look.as_str(), p.focus.minutes, p.panel_key.as_str()), ("rings", 25, PANEL_KEY));
    }
}
