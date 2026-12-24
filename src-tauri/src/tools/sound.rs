// Sound: choose where it plays, and give an app an output of its own.
//
// Always a list, never "next": outputs carry the names you give them and the
// ones you never use can be left out. Chosen from the panel, the now-playing
// card, this tool's page, or the key: hold it like Alt+Tab and tap down the
// list (last used first), let go to switch; one quick tap goes back to the
// last one.
//
// An app with a rule plays on its own output while that is plugged in, and on
// the main one when it isn't. Windows keeps such a choice for the program
// itself, so taking a rule away while its app is closed is done when the app
// next plays (`placed` remembers it, also with the tool off).
//
// A Mac has no way to give an app its own output, so there are no rules there
// (sound_macos.rs); the rest is the same.
//
// One thread (`watch`) looks every 3 s: outputs plugged in and out, apps with
// rules that have started.

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use afterglow_native::overlay::draw::Type;
use afterglow_native::toolart::{self, Choice};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

#[cfg(target_os = "macos")]
use super::sound_macos as system;
#[cfg(windows)]
use super::sound_windows as system;
use super::{Tools, glass, keys_or, screens};

const KEY: &str = "Ctrl+Alt+KeyS";
/// Held this long, the list shows; a quicker tap only switches
const HELD: Duration = Duration::from_millis(220);

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Prefs {
    /// every output seen, with the user's names
    pub outs: Vec<Out>,
    pub rules: Vec<Rule>,
    pub key: String,
    /// the output's line on the now-playing card
    pub card: bool,
    // what the page doesn't change:
    /// output ids, the last used first
    pub used: Vec<String>,
    /// programs Windows still keeps an output for, because of a rule
    pub placed: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Out {
    pub id: String,
    /// Windows' name for it
    pub system: String,
    pub name: String,
    /// left out of every list
    pub hidden: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Rule {
    /// the program, "Overwatch.exe"
    pub app: String,
    pub out: String,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { outs: vec![], rules: vec![], key: KEY.into(), card: true, used: vec![], placed: vec![] }
    }
}

impl Prefs {
    pub fn tidy(mut self) -> Prefs {
        self.key = keys_or(&self.key, KEY);
        for o in &mut self.outs {
            o.name = o.name.trim().chars().filter(|c| !c.is_control()).take(24).collect();
            if o.name.is_empty() {
                o.name = short(&o.system);
            }
        }
        self.outs.retain(|o| !o.id.is_empty());
        self.rules.retain(|r| !r.app.trim().is_empty() && !r.out.is_empty());
        self.used.truncate(16);
        self
    }

    /// From the page: what only this file changes stays as it is saved
    pub fn keep(self, old: &Prefs) -> Prefs {
        Prefs { used: old.used.clone(), placed: old.placed.clone(), ..self }
    }

    fn out(&self, id: &str) -> Option<&Out> {
        self.outs.iter().find(|o| o.id == id)
    }
    #[cfg_attr(not(windows), allow(dead_code))]
    fn rule(&self, program: &str) -> Option<&Rule> {
        self.rules.iter().find(|r| r.app.eq_ignore_ascii_case(program))
    }
}

/// "Headphones (2- USB Audio Device)" to "headphones"
fn short(system: &str) -> String {
    system.split(" (").next().unwrap_or(system).trim().to_lowercase()
}

/// "Overwatch.exe" to "Overwatch"
pub fn app_name(program: &str) -> &str {
    program.rsplit_once('.').map_or(program, |(name, _)| name)
}

#[derive(Default)]
pub struct State {
    seen: Mutex<Seen>,
    bell: (Mutex<bool>, Condvar),
    watching: Mutex<u64>,
    /// the key's list: where it stands and when it was last pressed
    picking: Mutex<Option<Picking>>,
}

#[derive(Default, Clone, PartialEq)]
struct Seen {
    /// outputs plugged in now
    plugged: Vec<String>,
    main: Option<String>,
    /// programs with sound open
    playing: Vec<String>,
    /// why the last change didn't work
    trouble: Option<String>,
}

struct Picking {
    at: usize,
    pressed: Instant,
}

fn tool(app: &AppHandle) -> tauri::State<'_, Tools> {
    app.state::<Tools>()
}

fn seen(app: &AppHandle) -> Seen {
    tool(app).sound.seen.lock().unwrap().clone()
}

pub fn switch(app: &AppHandle, on: bool) {
    let left = !super::prefs(app).sound.placed.is_empty();
    if !on {
        *tool(app).sound.seen.lock().unwrap() = Seen::default();
    }
    if on || left {
        let me = {
            let tools = tool(app);
            let mut w = tools.sound.watching.lock().unwrap();
            *w += 1;
            *w
        };
        let app = app.clone();
        std::thread::spawn(move || watch(&app, me));
    }
    nudge(app);
    card(app);
}

fn nudge(app: &AppHandle) {
    let tools = tool(app);
    *tools.sound.bell.0.lock().unwrap() = true;
    tools.sound.bell.1.notify_all();
}

/// The page changed the names or the rules
pub fn told(app: &AppHandle) {
    nudge(app);
    card(app);
}

fn watch(app: &AppHandle, me: u64) {
    loop {
        let tools = tool(app);
        if *tools.sound.watching.lock().unwrap() != me {
            return;
        }
        let on = super::is_on(app, "sound");
        if on {
            look(app);
        }
        rules(app, on);
        if !on && super::prefs(app).sound.placed.is_empty() {
            return; // everything is put back
        }
        let (flag, bell) = &tools.sound.bell;
        let mut due = flag.lock().unwrap();
        if !*due {
            due = bell.wait_timeout(due, Duration::from_secs(if on { 3 } else { 20 })).unwrap().0;
        }
        *due = false;
    }
}

/// What's plugged in, and what plays?
#[cfg(any(windows, target_os = "macos"))]
fn look(app: &AppHandle) {
    let devices = system::devices();
    let mut playing: Vec<String> = system::playing().into_iter().map(|p| p.1).collect();
    playing.sort_by_key(|p| p.to_lowercase());
    playing.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    let was = seen(app);
    let now = Seen { plugged: devices.iter().map(|d| d.id.clone()).collect(), main: system::default(), playing, trouble: was.trouble.clone() };
    let p = super::prefs(app).sound;
    let new: Vec<&system::Device> = devices.iter().filter(|d| p.out(&d.id).is_none()).collect();
    if !new.is_empty() {
        super::change(app, |s| {
            for d in new {
                // two "speakers": the second goes by what's in the brackets
                let mut name = short(&d.name);
                if s.sound.outs.iter().any(|o| o.name == name) {
                    name = d.name.split_once(" (").map_or(d.name.as_str(), |(_, in_)| in_.trim_end_matches(')')).to_lowercase().chars().take(24).collect();
                }
                s.sound.outs.push(Out { id: d.id.clone(), system: d.name.clone(), name, hidden: false });
            }
        });
    }
    // changed in the system's own settings: that's used last too
    if let Some(main) = &now.main
        && p.used.first() != Some(main)
    {
        used(app, main);
    }
    if now != was {
        *tool(app).sound.seen.lock().unwrap() = now;
        super::changed(app);
        card(app);
    }
}
#[cfg(not(any(windows, target_os = "macos")))]
fn look(_app: &AppHandle) {}

fn used(app: &AppHandle, id: &str) {
    super::change(app, |p| {
        p.sound.used.retain(|u| u != id);
        p.sound.used.insert(0, id.to_string());
    });
}

/// Every running app with a rule on its own output, every other one that had
/// one back on the main one
#[cfg(windows)]
fn rules(app: &AppHandle, on: bool) {
    let p = super::prefs(app).sound;
    if p.placed.is_empty() && (!on || p.rules.is_empty()) {
        return;
    }
    let plugged = seen(app).plugged;
    let mut placed = p.placed.clone();
    let mut trouble = None;
    static DONE: Mutex<Vec<(u32, Option<String>)>> = Mutex::new(Vec::new());
    let mut done = DONE.lock().unwrap();
    let playing = system::playing();
    done.retain(|(pid, _)| playing.iter().any(|p| p.0 == *pid));
    for (pid, program) in &playing {
        let rule = if on { p.rule(program) } else { None };
        // (unplugged: it plays on the main one until it's back)
        let want = rule.map(|r| r.out.clone()).filter(|o| plugged.contains(o));
        let had = placed.iter().any(|a| a.eq_ignore_ascii_case(program));
        if (want.is_none() && !had) || done.contains(&(*pid, want.clone())) {
            continue;
        }
        match system::set_app(*pid, want.as_deref()) {
            Ok(()) => {
                done.retain(|d| d.0 != *pid);
                done.push((*pid, want.clone()));
                if want.is_some() && !had {
                    placed.push(program.clone());
                } else if rule.is_none() {
                    placed.retain(|a| !a.eq_ignore_ascii_case(program));
                }
            }
            Err(e) => trouble = Some(format!("Windows didn't let {} move: {}", app_name(program), e.message())),
        }
    }
    if placed != p.placed {
        super::change(app, |s| s.sound.placed = placed);
    }
    say_trouble(app, trouble);
}
#[cfg(not(windows))]
fn rules(_app: &AppHandle, _on: bool) {}

fn say_trouble(app: &AppHandle, trouble: Option<String>) {
    let tools = tool(app);
    let mut seen = tools.sound.seen.lock().unwrap();
    if seen.trouble != trouble {
        if let Some(t) = &trouble {
            crate::alog!("afterglow: sound: {t}");
        }
        seen.trouble = trouble;
    }
}

/// The outputs to choose from: plugged in and not left out, the last used first
fn choices(p: &Prefs, plugged: &[String]) -> Vec<Out> {
    let mut list: Vec<Out> = p.outs.iter().filter(|o| !o.hidden && plugged.contains(&o.id)).cloned().collect();
    list.sort_by_key(|o| p.used.iter().position(|u| *u == o.id).unwrap_or(usize::MAX));
    list
}

/// Play on this one from now on
pub fn choose(app: &AppHandle, id: &str) -> Result<String, String> {
    let p = super::prefs(app).sound;
    let name = p.out(id).ok_or("no output by that name")?.name.clone();
    if !seen(app).plugged.iter().any(|o| o == id) {
        return Err(format!("{name} isn't plugged in"));
    }
    #[cfg(any(windows, target_os = "macos"))]
    if let Err(e) = system::set_default(id) {
        let why = format!("{} didn't let the output change: {}", if cfg!(windows) { "Windows" } else { "macOS" }, e.message());
        say_trouble(app, Some(why.clone()));
        return Err(why);
    }
    crate::alog!("afterglow: sound: another output");
    tool(app).sound.seen.lock().unwrap().main = Some(id.to_string());
    used(app, id);
    card(app);
    Ok(name)
}

/// By name, or its beginning ("sound desk")
pub fn choose_by_name(app: &AppHandle, name: &str) -> Result<String, String> {
    let name = name.trim().to_lowercase();
    let list = choices(&super::prefs(app).sound, &seen(app).plugged);
    let hit = list.iter().find(|o| o.name.to_lowercase().starts_with(&name)).or_else(|| list.iter().find(|o| o.name.to_lowercase().contains(&name)));
    choose(app, &hit.filter(|_| !name.is_empty()).ok_or("no output by that name")?.id)
}

/// The ids of the outputs to choose from
pub fn shown(app: &AppHandle) -> Vec<String> {
    choices(&super::prefs(app).sound, &seen(app).plugged).into_iter().map(|o| o.id).collect()
}

/// The names the panel offers
pub fn names(app: &AppHandle) -> Vec<String> {
    choices(&super::prefs(app).sound, &seen(app).plugged).into_iter().map(|o| o.name).collect()
}

// ---- the now-playing card ----

/// The program of the app that's playing the card's song, when it has a rule
fn cards_rule(app: &AppHandle, p: &Prefs) -> Option<usize> {
    let player = crate::nowplaying::player(app)?.to_lowercase();
    p.rules.iter().position(|r| player.contains(&app_name(&r.app).to_lowercase()))
}

/// Tell the card what it plays on, and what else there is
pub fn card(app: &AppHandle) {
    let p = super::prefs(app).sound;
    let seen = seen(app);
    if !p.card || !super::is_on(app, "sound") || seen.main.is_none() {
        return crate::nativewall::event("sound", json!({ "on": false }));
    }
    let own = cards_rule(app, &p).map(|i| p.rules[i].out.clone()).filter(|o| seen.plugged.contains(o));
    let now = own.or(seen.main).unwrap_or_default();
    let list: Vec<Value> = choices(&p, &seen.plugged).iter().map(|o| json!({ "id": o.id, "name": o.name, "on": o.id == now })).collect();
    let name = p.out(&now).map_or("", |o| &o.name);
    crate::nativewall::event("sound", json!({ "on": list.len() > 1, "name": name, "list": list }));
}

/// Chosen on the card: a player with a rule changes its rule, any other the main output
pub fn from_card(app: &AppHandle, id: &str) {
    let p = super::prefs(app).sound;
    match cards_rule(app, &p) {
        Some(i) => {
            super::change(app, |s| {
                if let Some(r) = s.sound.rules.get_mut(i) {
                    r.out = id.to_string();
                }
            });
            told(app);
        }
        None => {
            let _ = choose(app, id);
        }
    }
}

// ---- the key ----

pub fn key(app: &AppHandle, pressed: bool) {
    if !pressed {
        return; // (letting go is seen by `pick`: it's the held keys that count)
    }
    let list = choices(&super::prefs(app).sound, &seen(app).plugged);
    if list.len() < 2 {
        return;
    }
    let tools = tool(app);
    let mut picking = tools.sound.picking.lock().unwrap();
    match picking.as_mut() {
        Some(p) => {
            p.at = (p.at + 1) % list.len();
            p.pressed = Instant::now();
        }
        None => {
            *picking = Some(Picking { at: 1, pressed: Instant::now() });
            let app = app.clone();
            std::thread::spawn(move || pick(&app, &list));
        }
    }
}

/// From the first press until the keys are let go
fn pick(app: &AppHandle, list: &[Out]) {
    let main = seen(app).main;
    let screen = screens::cursor(app).and_then(|at| screens::under(app, at)).map(|s| s.1);
    let mut ty = Type::default();
    let mut shown = None;
    let t0 = Instant::now();
    let mut draw = |at: usize| {
        let Some(s) = screen else { return };
        let rows: Vec<Choice> = list.iter().enumerate().map(|(i, o)| Choice { text: o.name.clone(), picked: i == at, used: Some(&o.id) == main.as_ref() }).collect();
        let art = toolart::list(&mut ty, s.scale as f32, &rows, super::focus::GREEN.map(|c| c as f32));
        let (x, y) = (s.x + (s.w as i32 - art.w as i32) / 2, s.y + (s.h as i32 - art.h as i32) / 2);
        glass::with(app, |g| g.put(glass::LIST, glass::picture(x, y, art, 1.0)));
    };
    let at = loop {
        std::thread::sleep(Duration::from_millis(15));
        let (at, pressed) = match tool(app).sound.picking.lock().unwrap().as_ref() {
            Some(p) => (p.at, p.pressed),
            None => return,
        };
        // (a key without Ctrl, Alt or Shift can't be held on to: a moment does)
        let held = modifier_held() || pressed.elapsed() < Duration::from_millis(40);
        if !held {
            break at;
        }
        if t0.elapsed() > HELD && shown != Some(at) {
            shown = Some(at);
            draw(at);
        }
    };
    *tool(app).sound.picking.lock().unwrap() = None;
    draw(at);
    let _ = choose(app, &list[at].id);
    // what it is now, a moment longer
    std::thread::sleep(Duration::from_millis(700));
    for k in (0..=10).rev() {
        if tool(app).sound.picking.lock().unwrap().is_some() {
            return; // the keys are held again: that list is on now
        }
        glass::with(app, |g| g.alpha(glass::LIST, glass::byte(k as f32 / 10.0)));
        std::thread::sleep(Duration::from_millis(30));
    }
    glass::with(app, |g| g.drop_pane(glass::LIST));
}

#[cfg(windows)]
fn modifier_held() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT};
    [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0)
}
#[cfg(target_os = "macos")]
use super::macos::modifier_held;
#[cfg(not(any(windows, target_os = "macos")))]
fn modifier_held() -> bool {
    false
}

// ---- for Settings and the panel ----

pub fn act(app: &AppHandle, what: &str, v: &Value) -> Result<Value, String> {
    match what {
        "choose" => choose(app, v.as_str().unwrap_or("")).map(|n| json!(n)),
        _ => Err(format!("sound can't {what}")),
    }
}

pub fn word(app: &AppHandle) -> String {
    let main = seen(app).main.unwrap_or_default();
    super::prefs(app).sound.out(&main).map_or(String::new(), |o| o.name.clone())
}

pub fn state(app: &AppHandle) -> Value {
    let p = super::prefs(app).sound;
    let s = seen(app);
    let playing: Vec<Value> = s.playing.iter().map(|a| json!({ "app": a, "name": app_name(a) })).collect();
    let rules: Vec<Value> = p.rules.iter().map(|r| json!({ "app": r.app, "name": app_name(&r.app), "out": r.out, "running": s.playing.iter().any(|a| a.eq_ignore_ascii_case(&r.app)), "plugged": s.plugged.contains(&r.out) })).collect();
    json!({ "rules_too": cfg!(windows), "main": s.main, "plugged": s.plugged, "playing": playing, "rules": rules, "trouble": s.trouble, "order": choices(&p, &s.plugged).iter().map(|o| o.id.clone()).collect::<Vec<_>>() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prefs() -> Prefs {
        let out = |id: &str, name: &str, hidden| Out { id: id.into(), system: name.into(), name: name.into(), hidden };
        Prefs { outs: vec![out("a", "desk", false), out("b", "headphones", false), out("c", "monitor", true), out("d", "living room", false)], used: vec!["d".into(), "a".into()], ..Prefs::default() }
    }

    #[test]
    fn the_last_used_comes_first_and_hidden_ones_never() {
        let plugged = ["a", "b", "c", "d"].map(String::from);
        let names = |p: &[String]| choices(&prefs(), p).into_iter().map(|o| o.id).collect::<Vec<_>>();
        assert_eq!(names(&plugged), ["d", "a", "b"]);
        assert_eq!(names(&plugged[..2]), ["a", "b"]);
    }

    #[test]
    fn short_names() {
        assert_eq!(short("Headphones (2- USB Audio Device)"), "headphones");
        assert_eq!(app_name("Overwatch.exe"), "Overwatch");
    }

    #[test]
    fn a_rule_finds_its_program_whatever_the_capitals() {
        let p = Prefs { rules: vec![Rule { app: "Discord.exe".into(), out: "b".into() }], ..prefs() }.tidy();
        assert!(p.rule("discord.exe").is_some() && p.rule("chrome.exe").is_none());
        let back = Prefs::default().keep(&prefs());
        assert_eq!(back.used, prefs().used);
    }
}
