// Monitors: their own brightness, contrast, colour, volume and input, over the
// video cable (ddc.rs), without their buttons. One click sets them all (a
// mode), and they dim at night.
//
// Each monitor has a `day` level, what the user set, kept in settings.json.
// At night it goes towards the night level; changing it by hand at night
// counts until morning. Levels go from 100 down to 0, the monitor's own
// lowest, and with "darker than the monitor goes" on below 0: a black veil
// over the picture. A monitor that doesn't answer has only the veil.
//
// Messages to a monitor are slow (40 ms and more), so each has a thread of its
// own (`worker`) that does what it's told in order, skips what a later order
// has overtaken, and reads back what the monitor made of it. One more thread
// (`watch`) looks for monitors coming and going, and at the time of day.
//
// Switched off, every monitor gets back the settings it had when the tool was
// switched on; when AfterGlow quits at night, its day level.

use std::collections::BTreeMap;
use std::sync::mpsc::{RecvTimeoutError, Receiver, Sender, channel};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use afterglow_native::overlay::draw::Type;
use afterglow_native::toolart;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use super::ddc::{self, Line};
use super::vcp::{self, BRIGHTNESS, COLOUR, CONTRAST, Colour, Found, INPUT, VOLUME};
use super::{Tools, glass, keys_or, one_of, screens, sun};

pub const NIGHTS: &[&str] = &["sun", "off", "mine"];
pub const FADES: &[u32] = &[60, 20, 120];
/// The veil never makes a screen unreadable
const DARKEST: i32 = -60;
/// The lowest for a monitor that has only the veil
const VEIL_ONLY: i32 = 20;
/// How warm the night is, kelvin
const NIGHT_KELVIN: u32 = 4000;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Prefs {
    /// brightness changes on all of them at once
    pub together: bool,
    pub modes: Vec<Mode>,
    /// the mode chosen last ("" once anything is changed after it)
    pub mode: String,
    pub night: String,
    /// "my times": dark from and until these hours
    pub from: u32,
    pub to: u32,
    pub night_level: i32,
    pub warm: bool,
    /// minutes
    pub fade: u32,
    /// a line along the edge when brightness changes
    pub line: bool,
    pub veil: bool,
    pub brighter: String,
    pub dimmer: String,
    // what the page doesn't change:
    /// each monitor's day level
    pub day: BTreeMap<String, Day>,
    /// night has dimmed them now (after a crash, they need putting right)
    pub dimmed: bool,
    /// what each monitor had when the tool was switched on: (code, value)
    pub before: BTreeMap<String, Vec<(u8, u32)>>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Day {
    pub level: i32,
    #[serde(default)]
    pub colour: Option<u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Mode {
    pub name: String,
    pub level: i32,
    pub kelvin: u32,
    /// monitors with a level of their own in this mode
    pub each: BTreeMap<String, i32>,
}

impl Default for Mode {
    fn default() -> Self {
        Mode { name: String::new(), level: 70, kelvin: 6500, each: BTreeMap::new() }
    }
}

impl Default for Prefs {
    fn default() -> Self {
        let mode = |name: &str, level, kelvin| Mode { name: name.into(), level, kelvin, each: BTreeMap::new() };
        Prefs {
            together: false,
            modes: vec![mode("day", 70, 6500), mode("night", 30, 4000), mode("game", 90, 6500), mode("reading", 50, 5000)],
            mode: String::new(),
            night: "off".into(),
            from: 22,
            to: 7,
            night_level: 30,
            warm: true,
            fade: 60,
            line: true,
            veil: false,
            brighter: "Ctrl+Alt+ArrowUp".into(),
            dimmer: "Ctrl+Alt+ArrowDown".into(),
            day: BTreeMap::new(),
            dimmed: false,
            before: BTreeMap::new(),
        }
    }
}

impl Prefs {
    pub fn tidy(mut self) -> Prefs {
        let d = Prefs::default();
        self.night = one_of(&self.night, NIGHTS);
        (self.from, self.to) = (self.from % 24, self.to % 24);
        self.night_level = self.night_level.clamp(0, 100);
        if !FADES.contains(&self.fade) {
            self.fade = FADES[0];
        }
        self.brighter = keys_or(&self.brighter, &d.brighter);
        self.dimmer = keys_or(&self.dimmer, &d.dimmer);
        for m in &mut self.modes {
            m.name = m.name.trim().chars().filter(|c| !c.is_control()).take(16).collect();
            m.level = m.level.clamp(0, 100);
        }
        self.modes.retain(|m| !m.name.is_empty());
        self.modes.truncate(12);
        self
    }

    /// From the page: what only this file changes stays as it is saved
    pub fn keep(self, old: &Prefs) -> Prefs {
        Prefs { day: old.day.clone(), dimmed: old.dimmed, before: old.before.clone(), mode: old.mode.clone(), modes: old.modes.clone(), ..self }
    }
}

/// How far into the night `h` is: 0 day, 1 night. It gets dark over `fade`
/// hours after `from`, and light over `fade` hours before `to`.
fn night_at(h: f64, from: f64, to: f64, fade: f64) -> f64 {
    let (len, since) = ((to - from).rem_euclid(24.0), (h - from).rem_euclid(24.0));
    if since >= len { 0.0 } else { (since / fade).min((len - since) / fade).min(1.0) }
}

/// (from, to) today, local hours; None: it never gets dark
fn hours(p: &Prefs, ms: f64) -> Option<(f64, f64)> {
    match p.night.as_str() {
        "off" => None,
        "mine" => Some((p.from as f64, p.to as f64)),
        _ => Some(sun::sunset_and_sunrise(ms)),
    }
}

/// A day level at this much night: never brighter than by day
fn dimmed(day: i32, night_level: i32, n: f64) -> i32 {
    day + ((night_level.min(day) - day) as f64 * n).round() as i32
}

/// The colour nearest to a warmth
fn nearest(colours: &[Colour], kelvin: u32) -> Option<Colour> {
    colours.iter().copied().min_by_key(|c| c.2.abs_diff(kelvin))
}

fn kelvin_of(colours: &[Colour], value: Option<u32>) -> u32 {
    value.and_then(|v| colours.iter().find(|c| c.0 == vcp::low(v))).map_or(6500, |c| c.2)
}

// ---- the monitors, as known now ----

#[derive(Default)]
pub struct State {
    list: Mutex<Vec<Mon>>,
    last: Mutex<Option<Last>>,
    /// the watch's bell, and which watch is the current one (0: none)
    bell: (Mutex<bool>, Condvar),
    watching: Mutex<u64>,
    /// one count a monitor's line on the edge, so an old one's fade stops
    lines: Mutex<BTreeMap<usize, u64>>,
}

struct Mon {
    found: Found,
    /// None: still asking
    answers: Option<bool>,
    /// each setting's value and maximum
    values: BTreeMap<u8, vcp::Value>,
    /// why a setting can't be changed
    why: BTreeMap<u8, String>,
    colours: Vec<Colour>,
    inputs: Vec<(u32, &'static str)>,
    /// how bright it should be now (below 0: with the veil)
    level: i32,
    /// changed by hand tonight: counts until it's day
    by_hand: bool,
    colour_by_hand: bool,
    orders: Sender<Order>,
}

enum Order {
    Set(u8, u32),
    /// look again: the monitor has buttons too
    Read,
    /// these last ones, then say so
    Finish(Vec<(u8, u32)>, Sender<()>),
}

impl Mon {
    fn now(&self, code: u8) -> Option<u32> {
        self.values.get(&code).map(|v| v.now)
    }
    fn percent(&self, code: u8) -> Option<i32> {
        self.values.get(&code).map(|v| (v.now as f64 * 100.0 / v.max.max(1) as f64).round() as i32)
    }
    fn raw(&self, code: u8, percent: i32) -> u32 {
        let max = self.values.get(&code).map_or(100, |v| v.max.max(1));
        (percent.clamp(0, 100) as f64 * max as f64 / 100.0).round() as u32
    }
    fn lowest(&self, veil: bool) -> i32 {
        if self.answers != Some(true) { VEIL_ONLY } else if veil { DARKEST } else { 0 }
    }
    /// How black its veil is at its level
    fn veil(&self) -> f32 {
        if self.answers == Some(true) { (-self.level).max(0) as f32 / 100.0 } else { (100 - self.level).clamp(0, 80) as f32 / 100.0 }
    }
    /// Order a setting, and take it as so until the monitor says otherwise
    fn order(&mut self, code: u8, value: u32) {
        if self.now(code) == Some(value) {
            return;
        }
        if let Some(v) = self.values.get_mut(&code) {
            v.now = value;
        }
        let _ = self.orders.send(Order::Set(code, value));
    }
}

/// The last change by hand, to take back: which monitor, what, how it was
struct Last {
    text: String,
    what: String,
    was: Vec<(String, u8, i32)>,
    at: Instant,
}

fn tool(app: &AppHandle) -> tauri::State<'_, Tools> {
    app.state::<Tools>()
}

fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

fn night(p: &Prefs) -> f64 {
    let ms = now_ms();
    hours(p, ms).map_or(0.0, |(from, to)| night_at(sun::local_hours(ms), from, to, p.fade as f64 / 60.0))
}

pub fn switch(app: &AppHandle, on: bool) {
    let tools = tool(app);
    if on {
        let me = {
            let mut w = tools.monitors.watching.lock().unwrap();
            *w = now_ms() as u64;
            *w
        };
        let app = app.clone();
        std::thread::spawn(move || watch(&app, me));
        return;
    }
    *tools.monitors.watching.lock().unwrap() = 0;
    nudge(app);
    let before = super::prefs(app).monitors.before;
    finish(app, Duration::from_secs(4), |m| {
        let was = before.get(&m.found.key)?;
        // only what has changed since; the input stays: it's what you're looking at
        Some(was.iter().copied().filter(|(code, v)| *code != INPUT && m.now(*code).is_some_and(|n| n != *v)).collect())
    });
    super::change(app, |p| {
        p.monitors.day.clear();
        p.monitors.before.clear();
        p.monitors.dimmed = false;
        p.monitors.mode.clear();
    });
}

/// AfterGlow quits: nobody would brighten them in the morning
pub fn quit(app: &AppHandle) {
    let p = super::prefs(app).monitors;
    if !p.dimmed {
        return;
    }
    finish(app, Duration::from_millis(1500), |m| {
        let day = p.day.get(&m.found.key)?;
        let mut last = vec![(BRIGHTNESS, m.raw(BRIGHTNESS, day.level))];
        last.extend(day.colour.map(|c| (COLOUR, c)));
        last.retain(|(code, v)| m.now(*code).is_some_and(|n| n != *v));
        Some(last)
    });
    super::change(app, |p| p.monitors.dimmed = false);
}

/// The last orders to every monitor, and wait until they're done (not forever)
fn finish(app: &AppHandle, wait: Duration, last: impl Fn(&Mon) -> Option<Vec<(u8, u32)>>) {
    let monitors = std::mem::take(&mut *tool(app).monitors.list.lock().unwrap());
    *tool(app).monitors.last.lock().unwrap() = None;
    let (done, all_done) = channel();
    let mut waiting = 0;
    for m in &monitors {
        if let Some(orders) = last(m).filter(|o| !o.is_empty())
            && m.orders.send(Order::Finish(orders, done.clone())).is_ok()
        {
            waiting += 1;
        }
    }
    let until = Instant::now() + wait;
    for _ in 0..waiting {
        if all_done.recv_timeout(until.saturating_duration_since(Instant::now())).is_err() {
            crate::alog!("afterglow: monitors: one didn't answer in time");
        }
    }
    glass::with(app, |g| (0..monitors.len()).for_each(|i| g.drop_pane(glass::VEIL + i as u32)));
}

/// Look at the time and the settings again now
pub fn nudge(app: &AppHandle) {
    let tools = tool(app);
    *tools.monitors.bell.0.lock().unwrap() = true;
    tools.monitors.bell.1.notify_all();
}

fn watch(app: &AppHandle, me: u64) {
    loop {
        let tools = tool(app);
        if *tools.monitors.watching.lock().unwrap() != me {
            return;
        }
        look(app);
        by_the_clock(app);
        let (flag, bell) = &tools.monitors.bell;
        let mut due = flag.lock().unwrap();
        if !*due {
            due = bell.wait_timeout(due, Duration::from_secs(5)).unwrap().0;
        }
        *due = false;
    }
}

/// Monitors plugged in, unplugged or moved?
fn look(app: &AppHandle) {
    screens::all(app); // (on a Mac: which unit their places are in)
    let mut found = ddc::found();
    // counted as every tool does: the main one first
    found.sort_by_key(|f| ((f.x, f.y) != (0, 0), f.x, f.y));
    let tools = tool(app);
    let mut list = tools.monitors.list.lock().unwrap();
    if list.iter().map(|m| &m.found).eq(&found) {
        return;
    }
    let p = super::prefs(app).monitors;
    *list = found
        .into_iter()
        .map(|f| {
            let (orders, heard) = channel();
            let (a, g) = (app.clone(), f.clone());
            std::thread::spawn(move || worker(&a, &g, heard));
            let level = p.day.get(&f.key).map_or(100, |d| d.level);
            Mon { found: f, answers: None, values: BTreeMap::new(), why: BTreeMap::new(), colours: vec![], inputs: vec![], level, by_hand: false, colour_by_hand: false, orders }
        })
        .collect();
    drop(list);
    super::changed(app);
}

/// How often a monitor that didn't answer is asked again
const ASK_AGAIN: Duration = Duration::from_secs(20);

/// One monitor's own thread. Ends when its orders do (the monitor is gone or
/// the tool is off).
fn worker(app: &AppHandle, found: &Found, orders: Receiver<Order>) {
    let line = Line::open(found);
    let read = |codes: &[u8]| -> BTreeMap<u8, vcp::Value> {
        let Some(line) = &line else { return BTreeMap::new() };
        codes.iter().filter_map(|c| Some((*c, line.get(*c, 3)?))).collect()
    };
    // what it is and has, once it answers
    let meet = |mut values: BTreeMap<u8, vcp::Value>| {
        values.append(&mut read(&[CONTRAST, COLOUR, VOLUME, INPUT]));
        first_answer(app, found, true, values);
        let caps = line.as_ref().and_then(Line::capabilities);
        with_mon(app, &found.key, |m| {
            m.colours = if m.values.contains_key(&COLOUR) { vcp::colours(found.model(), caps.as_deref()) } else { vec![] };
            m.inputs = vcp::inputs(found.model(), caps.as_deref());
        });
        nudge(app);
        super::changed(app);
    };
    // does it answer at all? (a sleeping one may need a moment)
    let mut values = read(&[BRIGHTNESS]);
    for _ in 0..3 {
        if !values.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(400));
        values = read(&[BRIGHTNESS]);
    }
    let mut answers = !values.is_empty();
    if answers {
        meet(values);
    } else {
        first_answer(app, found, false, values);
        crate::alog!("afterglow: monitors: {} doesn't answer: only the veil", found.model());
        nudge(app);
        super::changed(app);
    }

    let mut next: Option<Order> = None;
    loop {
        let order = match next.take() {
            Some(order) => order,
            None if answers => match orders.recv() {
                Ok(order) => order,
                Err(_) => return,
            },
            // it may only be asleep, or just switched on: ask again now and then
            None => match orders.recv_timeout(ASK_AGAIN) {
                Ok(order) => order,
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {
                    let values = read(&[BRIGHTNESS]);
                    if !values.is_empty() {
                        crate::alog!("afterglow: monitors: {} answers now", found.model());
                        answers = true;
                        meet(values);
                    }
                    continue;
                }
            },
        };
        match order {
            Order::Set(code, value) => {
                // a slider being dragged sends many: only the last of a run counts
                let mut value = value;
                while let Ok(o) = orders.try_recv() {
                    match o {
                        Order::Set(c, v) if c == code => value = v,
                        other => {
                            next = Some(other);
                            break;
                        }
                    }
                }
                let Some(line) = &line else { continue };
                let made = line.set(code, value);
                with_mon(app, &found.key, |m| heard_back(m, code, value, made));
                super::changed(app);
            }
            Order::Read => {
                let new = read(&[BRIGHTNESS, CONTRAST, COLOUR, VOLUME, INPUT]);
                let turned = with_mon(app, &found.key, |m| {
                    let was = m.percent(BRIGHTNESS);
                    m.values.extend(new);
                    // its own buttons were used: that's by hand too
                    let now = m.percent(BRIGHTNESS);
                    (now != was && m.level >= 0).then_some(now).flatten()
                });
                if let Some(Some(level)) = turned {
                    by_hand(app, &found.key, level);
                }
                super::changed(app);
            }
            Order::Finish(last, done) => {
                if let Some(line) = &line {
                    for (code, value) in last {
                        let _ = line.set(code, value);
                    }
                }
                let _ = done.send(());
                return;
            }
        }
    }
}

fn with_mon<T>(app: &AppHandle, key: &str, f: impl FnOnce(&mut Mon) -> T) -> Option<T> {
    tool(app).monitors.list.lock().unwrap().iter_mut().find(|m| m.found.key == key).map(f)
}

/// What the monitor made of an order: kept, changed to something else, or refused
fn heard_back(m: &mut Mon, code: u8, asked: u32, made: Result<Option<vcp::Value>, ()>) {
    let near = |v: u32| v.abs_diff(asked) <= 1 || (matches!(code, COLOUR | INPUT) && vcp::low(v) == vcp::low(asked));
    match made {
        Ok(None) => {
            m.why.remove(&code);
        }
        Ok(Some(v)) if vcp::switched_off(m.found.model(), v.now) => {
            m.why.insert(code, "switched off in the monitor's picture mode".into());
        }
        Ok(Some(v)) if near(v.now) => {
            m.values.insert(code, v);
            m.why.remove(&code);
        }
        Ok(Some(v)) => {
            m.values.insert(code, v);
            m.why.insert(code, "held by the monitor's picture mode: set it to Custom in its own menu".into());
        }
        Err(()) => {
            m.why.insert(code, "the monitor didn't take it".into());
        }
    }
}

/// A monitor's first answer: keep what it had before, and its day level
fn first_answer(app: &AppHandle, found: &Found, answers: bool, values: BTreeMap<u8, vcp::Value>) {
    let p = super::prefs(app).monitors;
    let known = with_mon(app, &found.key, |m| {
        m.answers = Some(answers);
        m.values = values.clone();
        // it was dimmed when AfterGlow stopped without a goodbye: its day
        // level is the saved one. Else what it shows now is.
        let saved = p.day.get(&found.key).copied();
        let day = match (answers, m.percent(BRIGHTNESS)) {
            (true, Some(level)) if !p.dimmed || saved.is_none() => Day { level, colour: m.now(COLOUR) },
            _ => saved.unwrap_or(Day { level: 100, colour: None }),
        };
        m.level = if answers { m.percent(BRIGHTNESS).unwrap_or(day.level) } else { day.level };
        day
    });
    let Some(day) = known else { return };
    super::change(app, |p| {
        p.monitors.day.insert(found.key.clone(), day);
        if answers {
            p.monitors.before.entry(found.key.clone()).or_insert_with(|| values.iter().map(|(c, v)| (*c, v.now)).collect());
        }
    });
}

/// Every monitor as bright and warm as it should be at this hour
fn by_the_clock(app: &AppHandle) {
    let p = super::prefs(app).monitors;
    let n = night(&p);
    {
        let tools = tool(app);
        let mut list = tools.monitors.list.lock().unwrap();
        for m in list.iter_mut().filter(|m| m.answers.is_some()) {
            let Some(day) = p.day.get(&m.found.key) else { continue };
            if n == 0.0 {
                (m.by_hand, m.colour_by_hand) = (false, false);
            }
            if !m.by_hand {
                m.level = dimmed(day.level, p.night_level, n).max(m.lowest(p.veil));
                let raw = m.raw(BRIGHTNESS, m.level);
                m.order(BRIGHTNESS, raw);
            }
            if m.why.contains_key(&COLOUR) || m.colour_by_hand || m.answers != Some(true) {
                continue;
            }
            let warm = nearest(&m.colours, NIGHT_KELVIN).filter(|c| p.warm && n >= 0.5 && c.2 < kelvin_of(&m.colours, day.colour));
            if let Some(c) = warm.map(|c| c.0).or(day.colour)
                && m.now(COLOUR).is_some_and(|v| vcp::low(v) != vcp::low(c))
            {
                m.order(COLOUR, c);
            }
        }
    }
    veils(app);
    if p.dimmed != (n > 0.0) {
        super::change(app, |p| p.monitors.dimmed = n > 0.0);
    }
}

/// The black veils, as each monitor's level asks
fn veils(app: &AppHandle) {
    let want: Vec<(Found, f32)> = tool(app).monitors.list.lock().unwrap().iter().map(|m| (m.found.clone(), if m.answers.is_some() { m.veil() } else { 0.0 })).collect();
    if want.iter().all(|(_, a)| *a == 0.0) && !super::prefs(app).monitors.veil {
        // (most people never have one: don't open the panes for it)
        if tool(app).monitors.lines.lock().unwrap().is_empty() {
            return;
        }
    }
    glass::with(app, |g| {
        for (i, (f, a)) in want.iter().enumerate() {
            let id = glass::VEIL + i as u32;
            if *a == 0.0 {
                g.drop_pane(id);
            } else {
                g.put(id, glass::fill(f.x, f.y, f.w, f.h, [0, 0, 0], *a));
            }
        }
    });
}

// ---- changes by hand ----

/// A monitor was set to a level: its day level by day, tonight's at night
fn by_hand(app: &AppHandle, key: &str, level: i32) {
    let night = night(&super::prefs(app).monitors) > 0.0;
    with_mon(app, key, |m| {
        m.level = level;
        m.by_hand = night;
    });
    super::change(app, |p| {
        p.monitors.mode.clear();
        if !night {
            p.monitors.day.entry(key.to_string()).or_insert(Day { level, colour: None }).level = level;
        }
    });
}

fn colour_by_hand(app: &AppHandle, key: &str, value: u32) {
    let night = night(&super::prefs(app).monitors) > 0.0;
    with_mon(app, key, |m| m.colour_by_hand = night);
    super::change(app, |p| {
        p.monitors.mode.clear();
        if !night && let Some(day) = p.monitors.day.get_mut(key) {
            day.colour = Some(value);
        }
    });
}

/// Set some levels: each monitor's key and level. `flash`: with the line on its edge.
fn set_levels(app: &AppHandle, levels: &[(String, i32)], flash: bool) {
    let p = super::prefs(app).monitors;
    for (key, level) in levels {
        let done = {
            let tools = tool(app);
            let mut list = tools.monitors.list.lock().unwrap();
            list.iter_mut().enumerate().find(|(_, m)| m.found.key == *key && m.answers.is_some()).map(|(i, m)| {
                let level = (*level).clamp(m.lowest(p.veil), 100);
                let raw = m.raw(BRIGHTNESS, level);
                m.order(BRIGHTNESS, raw);
                (i, level)
            })
        };
        if let Some((i, level)) = done {
            by_hand(app, key, level);
            if flash && p.line {
                show_line(app, i, level);
            }
        }
    }
    veils(app);
}

fn remember(app: &AppHandle, what: &str, text: String, was: Vec<(String, u8, i32)>) {
    let tools = tool(app);
    let mut last = tools.monitors.last.lock().unwrap();
    match last.as_mut() {
        // one slide of a bar is one change
        Some(l) if l.what == what && l.at.elapsed() < Duration::from_secs(3) => (l.text, l.at) = (text, Instant::now()),
        _ => *last = Some(Last { text, what: what.into(), was, at: Instant::now() }),
    }
}

/// How bright they are now: (key, name, level)
fn levels(app: &AppHandle) -> Vec<(String, String, i32)> {
    tool(app).monitors.list.lock().unwrap().iter().map(|m| (m.found.key.clone(), m.found.name.clone(), m.level)).collect()
}

/// Every monitor to one level ("dim 40")
pub fn all_to(app: &AppHandle, level: i32) {
    let was = levels(app);
    remember(app, "all", format!("all monitors to {level}%"), was.iter().map(|(k, _, l)| (k.clone(), BRIGHTNESS, *l)).collect());
    set_levels(app, &was.into_iter().map(|(k, ..)| (k, level)).collect::<Vec<_>>(), true);
}

/// One monitor's level, and with "move together" the others' by as much
fn one_to(app: &AppHandle, key: &str, level: i32) {
    let was = levels(app);
    let Some((_, name, old)) = was.iter().find(|m| m.0 == key) else { return };
    let together = super::prefs(app).monitors.together;
    let moved: Vec<(String, i32)> = was.iter().filter(|m| together || m.0 == key).map(|m| (m.0.clone(), if m.0 == key { level } else { m.2 + level - old })).collect();
    remember(app, &format!("level {key}"), format!("brightness on {name}: {old} to {level}"), was.iter().filter(|m| together || m.0 == key).map(|m| (m.0.clone(), BRIGHTNESS, m.2)).collect());
    set_levels(app, &moved, true);
}

/// The keys: a step up or down on the monitor the cursor is on
pub fn step(app: &AppHandle, by: i32) {
    let Some((_, s)) = screens::cursor(app).and_then(|at| screens::under(app, at)) else { return };
    let here = {
        let tools = tool(app);
        let list = tools.monitors.list.lock().unwrap();
        list.iter().find(|m| (m.found.x, m.found.y) == (s.x, s.y)).map(|m| (m.found.key.clone(), m.level))
    };
    if let Some((key, level)) = here {
        // to the next ten
        let to = if by > 0 { (level.div_euclid(10) + 1) * 10 } else { (level + 9).div_euclid(10) * 10 - 10 };
        one_to(app, &key, to);
    }
}

pub fn set_mode(app: &AppHandle, name: &str) -> Result<(), String> {
    let p = super::prefs(app).monitors;
    let mode = p.modes.iter().find(|m| m.name.eq_ignore_ascii_case(name)).ok_or("no mode by that name")?;
    let mut was: Vec<(String, u8, i32)> = levels(app).into_iter().map(|(k, _, l)| (k, BRIGHTNESS, l)).collect();
    let to: Vec<(String, i32)> = was.iter().map(|(k, ..)| (k.clone(), mode.each.get(k).copied().unwrap_or(mode.level))).collect();
    let mut warmed = Vec::new();
    {
        let tools = tool(app);
        for m in tools.monitors.list.lock().unwrap().iter_mut() {
            if let (Some(c), Some(now)) = (nearest(&m.colours, mode.kelvin), m.now(COLOUR))
                && vcp::low(now) != c.0
            {
                was.push((m.found.key.clone(), COLOUR, now as i32));
                m.order(COLOUR, c.0);
                warmed.push((m.found.key.clone(), c.0));
            }
        }
    }
    warmed.iter().for_each(|(k, c)| colour_by_hand(app, k, *c));
    remember(app, "mode", format!("mode {}", mode.name), was);
    set_levels(app, &to, true);
    let name = mode.name.clone();
    super::change(app, |p| p.monitors.mode = name);
    Ok(())
}

fn undo(app: &AppHandle) {
    let Some(last) = tool(app).monitors.last.lock().unwrap().take() else { return };
    let mut back = Vec::new();
    for (key, code, was) in last.was {
        if code == BRIGHTNESS {
            back.push((key, was));
        } else {
            with_mon(app, &key, |m| m.order(code, was as u32));
            if code == COLOUR {
                colour_by_hand(app, &key, was as u32);
            }
        }
    }
    set_levels(app, &back, true);
}

pub fn act(app: &AppHandle, what: &str, v: &Value) -> Result<Value, String> {
    let key = v["key"].as_str().unwrap_or("").to_string();
    let to = v["to"].as_i64().unwrap_or(0);
    let code = match what {
        "level" => {
            one_to(app, &key, to as i32);
            return Ok(Value::Null);
        }
        "contrast" => CONTRAST,
        "volume" => VOLUME,
        "colour" => COLOUR,
        "input" => INPUT,
        "mode" => return set_mode(app, v.as_str().unwrap_or("")).map(|_| Value::Null),
        "make" => return make_mode(app, v.as_str().unwrap_or("")).map(|_| Value::Null),
        "drop" => {
            let name = v.as_str().unwrap_or("").to_string();
            super::change(app, |p| p.monitors.modes.retain(|m| m.name != name));
            return Ok(Value::Null);
        }
        "undo" => {
            undo(app);
            return Ok(Value::Null);
        }
        "read" => {
            let tools = tool(app);
            tools.monitors.list.lock().unwrap().iter().filter(|m| m.answers == Some(true)).for_each(|m| {
                let _ = m.orders.send(Order::Read);
            });
            return Ok(Value::Null);
        }
        _ => return Err(format!("monitors can't {what}")),
    };
    // one setting of one monitor. Only a value it was offered with.
    let done = with_mon(app, &key, |m| {
        let was = m.now(code)?;
        let (value, says) = match code {
            COLOUR => m.colours.iter().find(|c| c.0 as i64 == to).map(|c| (c.0, c.1.to_string()))?,
            INPUT => m.inputs.iter().find(|c| c.0 as i64 == to).map(|c| (c.0, c.1.to_string()))?,
            _ => (m.raw(code, to as i32), to.clamp(0, 100).to_string()),
        };
        m.order(code, value);
        Some((was, value, format!("{what} on {}: {says}", m.found.name)))
    });
    let Some((was, value, text)) = done.flatten() else { return Err("that monitor doesn't have it".into()) };
    if code == COLOUR {
        colour_by_hand(app, &key, value);
    }
    remember(app, &format!("{what} {key}"), text, vec![(key, code, was as i32)]);
    Ok(Value::Null)
}

/// "+ mode": how the monitors are now, under a name
fn make_mode(app: &AppHandle, name: &str) -> Result<(), String> {
    let name = name.trim().to_lowercase();
    if name.is_empty() {
        return Err("give it a name".into());
    }
    let mode = {
        let tools = tool(app);
        let list = tools.monitors.list.lock().unwrap();
        let first = list.first().ok_or("no monitor answers")?;
        Mode { name: name.clone(), level: first.level.clamp(0, 100), kelvin: kelvin_of(&first.colours, first.now(COLOUR)), each: list.iter().map(|m| (m.found.key.clone(), m.level.clamp(0, 100))).collect() }
    };
    super::change(app, |p| {
        match p.monitors.modes.iter_mut().find(|m| m.name == name) {
            Some(old) => *old = mode,
            None => p.monitors.modes.push(mode),
        }
        p.monitors.mode = name;
    });
    Ok(())
}

/// A line along the bottom of a monitor, as long as it is bright: 0.9 s, then
/// it fades over as long again
fn show_line(app: &AppHandle, i: usize, level: i32) {
    let me = {
        let tools = tool(app);
        let mut lines = tools.monitors.lines.lock().unwrap();
        let n = lines.entry(i).or_default();
        *n += 1;
        *n
    };
    let Some(s) = screens::all(app).get(i).copied() else { return };
    let app = app.clone();
    std::thread::spawn(move || {
        let id = glass::LEVEL + i as u32;
        let (x, y, w, h) = s.area;
        let art = toolart::level_line(&mut Type::default(), w, s.scale as f32, level.max(0) as u32, super::focus::GREEN.map(|c| c as f32));
        let top = y + h as i32 - art.h as i32;
        glass::with(&app, |g| g.put(id, glass::picture(x, top, art, 1.0)));
        let t0 = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(30));
            if tool(&app).monitors.lines.lock().unwrap().get(&i) != Some(&me) {
                return; // a newer one has taken its place
            }
            let a = 1.0 - ((t0.elapsed().as_secs_f32() - 0.9) / 0.9).max(0.0);
            if a <= 0.0 {
                break;
            }
            glass::with(&app, |g| g.alpha(id, glass::byte(a)));
        }
        glass::with(&app, |g| g.drop_pane(id));
    });
}

// ---- for Settings and the panel ----

pub fn word(app: &AppHandle) -> String {
    levels(app).iter().take(3).map(|(_, _, l)| l.max(&0).to_string()).collect::<Vec<_>>().join(" · ")
}

fn hhmm(h: f64) -> String {
    let m = (h * 60.0).round() as u32 % 1440;
    format!("{:02}:{:02}", m / 60, m % 60)
}

pub fn state(app: &AppHandle) -> Value {
    let p = super::prefs(app).monitors;
    let ms = now_ms();
    let hours = hours(&p, ms);
    let n = night(&p);
    let tools = tool(app);
    let list = tools.monitors.list.lock().unwrap();
    let monitors: Vec<Value> = list
        .iter()
        .map(|m| {
            json!({
                "key": m.found.key, "name": m.found.name, "size": format!("{} × {}", m.found.px.0, m.found.px.1),
                "answers": m.answers, "level": m.level, "lowest": m.lowest(p.veil), "level_why": m.why.get(&BRIGHTNESS),
                "contrast": m.percent(CONTRAST), "contrast_why": m.why.get(&CONTRAST),
                "volume": m.percent(VOLUME), "volume_why": m.why.get(&VOLUME),
                "colour": m.now(COLOUR).map(vcp::low), "colour_why": m.why.get(&COLOUR),
                "colours": m.colours.iter().map(|c| json!([c.0, c.1])).collect::<Vec<_>>(),
                "input": m.now(INPUT).map(vcp::low),
                "inputs": m.inputs.iter().map(|c| json!([c.0, c.1])).collect::<Vec<_>>(),
            })
        })
        .collect();
    drop(list);
    // the first monitor's day, an hour a character
    let day = tools.monitors.list.lock().unwrap().first().and_then(|m| p.day.get(&m.found.key)).map_or(100, |d| d.level);
    let curve: Vec<i32> = (0..24).map(|h| dimmed(day, p.night_level, hours.map_or(0.0, |(a, b)| night_at(h as f64 + 0.5, a, b, p.fade as f64 / 60.0)))).collect();
    let last = tools.monitors.last.lock().unwrap().as_ref().map(|l| l.text.clone());
    json!({
        "monitors": monitors, "last": last, "curve": curve, "hour": sun::local_hours(ms) as u32,
        "night": hours.map(|(a, b)| json!({ "now": n > 0.0, "from": hhmm(a), "to": hhmm(b) })),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn night_falls_after_sunset_and_lifts_before_sunrise() {
        let n = |h| night_at(h, 21.0, 7.0, 1.0);
        assert_eq!([n(12.0), n(20.9), n(21.5), n(23.0), n(3.0), n(6.5), n(7.0)], [0.0, 0.0, 0.5, 1.0, 1.0, 0.5, 0.0]);
        // the same hours over the day
        assert_eq!(night_at(12.0, 9.0, 17.0, 2.0), 1.0);
        // never dark when both are the same
        assert_eq!(night_at(9.0, 9.0, 9.0, 1.0), 0.0);
    }

    #[test]
    fn a_dim_day_is_never_brightened_by_night() {
        assert_eq!(dimmed(70, 30, 1.0), 30);
        assert_eq!(dimmed(70, 30, 0.5), 50);
        assert_eq!(dimmed(20, 30, 1.0), 20);
    }

    #[test]
    fn a_mode_takes_the_nearest_warmth_a_monitor_has() {
        let lg = vcp::colours("GSM5C64", Some("vcp(14(05 06 08))"));
        assert_eq!(nearest(&lg, 4000).unwrap().1, "6500k");
        let sam = vcp::colours("SAM75CB", None);
        assert_eq!(nearest(&sam, 5000).unwrap().1, "warm 1");
        assert_eq!(kelvin_of(&sam, Some(0)), 9300);
    }

    #[test]
    fn the_page_cannot_lose_what_was_there_before() {
        let old = Prefs { before: BTreeMap::from([("A#1".into(), vec![(BRIGHTNESS, 80)])]), dimmed: true, ..Prefs::default() };
        let new = Prefs { night: "off".into(), ..Prefs::default() }.keep(&old);
        assert!(new.night == "off" && new.dimmed && new.before == old.before);
    }

    fn mon(key: &str) -> Mon {
        let found = Found { key: key.into(), name: "x".into(), x: 0, y: 0, w: 1, h: 1, px: (1, 1), mm: (0, 0), screen: 0 };
        let values = BTreeMap::from([(BRIGHTNESS, vcp::Value { now: 50, max: 100 }), (CONTRAST, vcp::Value { now: 60, max: 100 })]);
        Mon { found, answers: Some(true), values, why: BTreeMap::new(), colours: vec![], inputs: vec![], level: 50, by_hand: false, colour_by_hand: false, orders: channel().0 }
    }

    #[test]
    fn a_refused_setting_says_why() {
        let mut m = mon("GSM5C64#1");
        heard_back(&mut m, CONTRAST, 80, Ok(Some(vcp::Value { now: 60, max: 100 })));
        assert!(m.why.contains_key(&CONTRAST) && m.now(CONTRAST) == Some(60));
        heard_back(&mut m, CONTRAST, 80, Ok(Some(vcp::Value { now: 80, max: 100 })));
        assert!(m.why.is_empty() && m.now(CONTRAST) == Some(80));
        let mut m = mon("SAM75CB#1");
        heard_back(&mut m, COLOUR, 3, Ok(Some(vcp::Value { now: 0xFD, max: 4 })));
        assert!(m.why[&COLOUR].contains("switched off"));
    }

    #[test]
    fn the_veil_begins_where_the_monitor_ends() {
        let mut m = mon("A#1");
        m.level = 0;
        assert_eq!(m.veil(), 0.0);
        m.level = -60;
        assert_eq!(m.veil(), 0.6);
        // one that doesn't answer has nothing else
        (m.answers, m.level) = (Some(false), 40);
        assert_eq!((m.veil(), m.lowest(false)), (0.6, 20));
    }
}
