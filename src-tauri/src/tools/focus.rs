// Focus: rounds of work and breaks, started on purpose, and the plain timer
// (panel only: "timer 4 tea").
//
// A round shows in one place, the user's choice (`shows`): its own segment on
// the edge (edge.rs asks `lights`), a companion made for it in a corner of the
// wallpaper, the desk pet's bubble, or the corner where the clock is (all
// three drawn by native/src/overlay, told by the "focus" event). A round ends
// with light along the bottom of every monitor, never a sound or a popup.
//
// While focusing, new messages can wait (`hold`: signals.rs holds them and
// replays them at the break, as when you're away), and the computer can be
// kept awake (awake.rs asks `awake_reason`).
//
// Times are wall-clock ends, so a round is over at the right moment also
// after the computer slept. One thread sleeps until the next end.

use std::sync::{Condvar, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use afterglow_native::toolart;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use super::{Tools, glass, keys_or, one_of, screens};

/// The brand's green for focus, a soft blue for a break, amber for the timer
pub const GREEN: [u8; 3] = [51, 255, 153];
pub const BLUE: [u8; 3] = [125, 200, 255];
pub const AMBER: [u8; 3] = [255, 190, 60];

pub const SHOWS: &[&str] = &["edge", "companion", "pet", "corner"];
pub const COMPANIONS: &[&str] = &["decode", "ember", "sunset"];
pub const PETS: &[&str] = &["headphones", "watching", "asleep", "none"];
const KEY: &str = "Ctrl+Alt+KeyF";
/// Rounds before the long break, and its minutes
const ROUNDS: u32 = 4;
const LONG: u64 = 15;
/// A timer that has ended stays lit this long, or until it's seen
const RANG: Duration = Duration::from_secs(60);
/// The longest a timer or a round can be, minutes
pub const MOST: u64 = 24 * 60;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Prefs {
    /// minutes of a round and of a break
    pub minutes: u64,
    pub rest: u64,
    /// a long break after four rounds
    pub long: bool,
    pub shows: String,
    pub companion: String,
    /// light along the edge when a round or a break ends
    pub glow: bool,
    /// what the desk pet does meanwhile
    pub pet: String,
    pub hold: bool,
    pub awake: bool,
    pub key: String,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { minutes: 25, rest: 5, long: true, shows: "edge".into(), companion: "decode".into(), glow: true, pet: "headphones".into(), hold: true, awake: true, key: KEY.into() }
    }
}

impl Prefs {
    pub fn tidy(mut self) -> Prefs {
        if !(1..=MOST).contains(&self.minutes) {
            self.minutes = 25;
        }
        if !(1..=MOST).contains(&self.rest) {
            self.rest = 5;
        }
        self.shows = one_of(&self.shows, SHOWS);
        self.companion = one_of(&self.companion, COMPANIONS);
        self.pet = one_of(&self.pet, PETS);
        self.key = keys_or(&self.key, KEY);
        self
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Focus,
    Break,
}

impl Phase {
    fn name(self) -> &'static str {
        if self == Phase::Focus { "focus" } else { "break" }
    }
    fn colour(self) -> [u8; 3] {
        if self == Phase::Focus { GREEN } else { BLUE }
    }
}

/// When it ends, or how much was left when it was paused
#[derive(Clone, Copy, PartialEq, Debug)]
enum End {
    At(SystemTime),
    Paused(Duration),
}

#[derive(Clone, PartialEq, Debug)]
struct Round {
    phase: Phase,
    n: u32,
    end: End,
    total: Duration,
    /// a round's minutes when it was started for another length than the saved one
    minutes: u64,
    /// messages waiting for the break
    held: u32,
}

impl Round {
    fn start(minutes: u64, now: SystemTime) -> Round {
        let total = mins(minutes);
        Round { phase: Phase::Focus, n: 1, end: End::At(now + total), total, minutes, held: 0 }
    }

    fn left(&self, now: SystemTime) -> Duration {
        match self.end {
            End::At(t) => t.duration_since(now).unwrap_or_default(),
            End::Paused(left) => left,
        }
    }

    fn running(&self) -> bool {
        matches!(self.end, End::At(_))
    }

    /// What follows once it has ended; None: that was all (after the long break)
    fn next(&self, p: &Prefs, now: SystemTime) -> Option<Round> {
        let (phase, n, minutes) = match self.phase {
            Phase::Focus if p.long && self.n >= ROUNDS => (Phase::Break, self.n, LONG),
            Phase::Focus => (Phase::Break, self.n, p.rest),
            Phase::Break if self.n >= ROUNDS && p.long => return None,
            Phase::Break => (Phase::Focus, self.n % ROUNDS + 1, self.minutes),
        };
        let total = mins(minutes);
        Some(Round { phase, n, end: End::At(now + total), total, minutes: self.minutes, held: 0 })
    }
}

#[derive(Clone, PartialEq, Debug)]
struct Timer {
    name: String,
    end: SystemTime,
    total: Duration,
    /// its end was shown
    rang: bool,
}

fn mins(m: u64) -> Duration {
    Duration::from_secs(m * 60)
}

/// "24:57", or "1:05:00" from an hour on
pub fn clock(left: Duration) -> String {
    // (a full 25 minutes reads 25:00, and 0:00 only at the end)
    let s = left.as_secs_f64().ceil() as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{:02}:{:02}", s / 60, s % 60) }
}

#[derive(Default)]
pub struct State {
    round: Mutex<Option<Round>>,
    timer: Mutex<Option<Timer>>,
    bell: (Mutex<bool>, Condvar),
}

fn state_of(app: &AppHandle) -> tauri::State<'_, Tools> {
    app.state::<Tools>()
}

fn round(app: &AppHandle) -> Option<Round> {
    state_of(app).focus.round.lock().unwrap().clone()
}

fn timer(app: &AppHandle) -> Option<Timer> {
    state_of(app).focus.timer.lock().unwrap().clone()
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            let wait = tick(&app);
            let tools = app.state::<Tools>();
            let (flag, bell) = &tools.focus.bell;
            let mut due = flag.lock().unwrap();
            while !*due {
                let (guard, timed_out) = match wait {
                    // (looked at every 20 s at most: the clock may be set)
                    Some(w) => bell.wait_timeout(due, w.min(Duration::from_secs(20))).map(|(g, t)| (g, t.timed_out())).unwrap(),
                    None => (bell.wait(due).unwrap(), false),
                };
                due = guard;
                if timed_out {
                    break;
                }
            }
            *due = false;
        }
    });
}

/// Anything over? How long until the next end (None: nothing runs)
fn tick(app: &AppHandle) -> Option<Duration> {
    let now = SystemTime::now();
    let p = super::prefs(app).focus;
    let mut ended = None;
    {
        let tools = state_of(app);
        let mut round = tools.focus.round.lock().unwrap();
        if let Some(r) = round.as_ref().filter(|r| r.running() && r.left(now).is_zero()) {
            let late = match r.end {
                End::At(t) => now.duration_since(t).unwrap_or_default(),
                End::Paused(_) => Duration::ZERO,
            };
            // nobody there since before this began (gone home, or the
            // computer slept through it): it stops instead of going on alone
            let alone = late > Duration::from_secs(120) || crate::platform::idle_seconds() > r.total.as_secs_f64().max(600.0);
            let next = if alone { None } else { r.next(&p, now) };
            ended = Some((r.phase, next.as_ref().map(|n| n.phase), alone));
            *round = next;
        }
    }
    if let Some((was, next, alone)) = ended {
        crate::alog!("afterglow: focus: {} over, {}", was.name(), next.map_or("that was the last one", Phase::name));
        told(app);
        crate::signals::refresh(app);
        if p.glow && !alone {
            // in the colour of what begins
            sweep(app, next.unwrap_or(Phase::Break).colour());
        }
    }
    let rang = {
        let tools = state_of(app);
        let mut timer = tools.focus.timer.lock().unwrap();
        let mut rang = false;
        if let Some(t) = timer.as_mut() {
            if now >= t.end && !t.rang {
                (t.rang, rang) = (true, true);
            }
            if now.duration_since(t.end).is_ok_and(|over| over >= RANG) {
                *timer = None;
            }
        }
        rang
    };
    if rang {
        crate::alog!("afterglow: timer over");
        glow(app, AMBER);
        crate::edge::nudge(app);
        super::changed(app);
    }
    // until the next end
    let round = round(app).filter(Round::running).map(|r| r.left(now));
    let timer = timer(app).map(|t| t.end.duration_since(now).unwrap_or(RANG));
    [round, timer].into_iter().flatten().min().map(|d| d + Duration::from_millis(30))
}

/// Everything that shows the round hears about a change
pub fn told(app: &AppHandle) {
    crate::nativewall::event("focus", event(app));
    crate::edge::nudge(app);
    crate::awake::nudge(app);
    super::changed(app);
    let tools = state_of(app);
    *tools.focus.bell.0.lock().unwrap() = true;
    tools.focus.bell.1.notify_all();
}

/// What the overlay on the wallpapers needs to draw the round by itself
pub fn event(app: &AppHandle) -> Value {
    let p = super::prefs(app).focus;
    let Some(r) = round(app) else { return json!({ "on": false }) };
    let ends = match r.end {
        End::At(t) => Some(t.duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as f64),
        End::Paused(_) => None,
    };
    // the main monitor's number among the walls'
    let main = crate::host::screens_now(app).iter().position(|s| (s.0, s.1) == (0, 0)).unwrap_or(0);
    json!({
        "on": true, "main": main, "phase": r.phase.name(), "round": r.n, "held": r.held,
        "ends": ends, "left": r.left(SystemTime::now()).as_millis() as f64, "total": r.total.as_millis() as f64,
        "shows": p.shows, "companion": p.companion, "pet": p.pet,
    })
}

// ---- what the rest of AfterGlow asks ----

/// Messages wait for the break right now
pub fn holding(app: &AppHandle) -> bool {
    let on = state_of(app).focus.round.lock().unwrap().as_ref().is_some_and(|r| r.running() && r.phase == Phase::Focus);
    on && super::prefs(app).focus.hold
}

/// One more message waits (signals.rs)
pub fn held_one(app: &AppHandle) {
    if let Some(r) = state_of(app).focus.round.lock().unwrap().as_mut() {
        r.held += 1;
    }
    crate::nativewall::event("focus", event(app));
    super::changed(app);
}

/// Some of them were a job's own news after all (signals.rs agent_told)
pub fn held_fewer(app: &AppHandle, n: u32) {
    if let Some(r) = state_of(app).focus.round.lock().unwrap().as_mut() {
        r.held = r.held.saturating_sub(n);
    }
    crate::nativewall::event("focus", event(app));
    super::changed(app);
}

pub fn awake_reason(app: &AppHandle) -> Option<String> {
    let on = state_of(app).focus.round.lock().unwrap().as_ref().is_some_and(Round::running);
    (on && super::prefs(app).focus.awake).then(|| "a focus round".to_string())
}

/// A segment for the edge
pub struct Light {
    /// "tool:focus" or "tool:timer"
    pub source: &'static str,
    pub name: String,
    pub kind: &'static str,
    /// what its tag says after the name
    pub says: String,
    pub colour: [u8; 3],
    /// how much of it is lit
    pub full: f32,
}

/// The round (when it shows on the edge) and the timer, as segments
pub fn lights(app: &AppHandle) -> Vec<Light> {
    let now = SystemTime::now();
    let mut lights = Vec::new();
    if let Some(r) = round(app).filter(|_| super::prefs(app).focus.shows == "edge") {
        let left = r.left(now);
        let mut says = clock(left);
        if !r.running() {
            says.push_str(" · paused");
        } else if r.held > 0 {
            says.push_str(&format!(" · {} held", r.held));
        }
        let full = 1.0 - left.as_secs_f32() / r.total.as_secs_f32().max(1.0);
        lights.push(Light { source: "tool:focus", name: r.phase.name().into(), kind: r.phase.name(), says, colour: r.phase.colour(), full });
    }
    if let Some(t) = timer(app) {
        let left = t.end.duration_since(now).unwrap_or_default();
        let name = if t.name.is_empty() { "timer".to_string() } else { t.name };
        let says = if t.rang { "done".into() } else { clock(left) };
        let full = 1.0 - left.as_secs_f32() / t.total.as_secs_f32().max(1.0);
        lights.push(Light { source: "tool:timer", name, kind: if t.rang { "rang" } else { "timer" }, says, colour: AMBER, full });
    }
    lights
}

/// The cursor rested on one of them: only a timer that has ended goes
pub fn seen(app: &AppHandle, source: &str) {
    if source == "tool:timer" && timer(app).is_some_and(|t| t.rang) {
        stop_timer(app);
    }
}

/// The sidebar's word: the time left
pub fn word(app: &AppHandle) -> (String, bool) {
    match round(app) {
        Some(r) => (clock(r.left(SystemTime::now())), r.running()),
        None => (String::new(), false),
    }
}

/// The status bar in Settings: "focus 24:57 · tea 03:57"
pub fn bar(app: &AppHandle) -> String {
    let now = SystemTime::now();
    let r = round(app).map(|r| format!("{} {}", r.phase.name(), clock(r.left(now))));
    let t = timer(app).filter(|t| !t.rang).map(|t| format!("{} {}", if t.name.is_empty() { "timer" } else { &t.name }, clock(t.end.duration_since(now).unwrap_or_default())));
    [r, t].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// For the page and the panel
pub fn state(app: &AppHandle) -> Value {
    let now = SystemTime::now();
    let r = round(app).map(|r| json!({ "phase": r.phase.name(), "left": clock(r.left(now)), "running": r.running(), "round": r.n, "held": r.held }));
    let t = timer(app).filter(|t| !t.rang).map(|t| json!({ "name": t.name, "left": clock(t.end.duration_since(now).unwrap_or_default()) }));
    json!({ "round": r, "timer": t, "pet": app.state::<crate::host::Host>().settings.lock().unwrap().deskpet.on })
}

// ---- buttons, keys and typed lines ----

/// Start a round; other minutes than the saved ones are for this time only
pub fn begin(app: &AppHandle, minutes: Option<u64>) -> u64 {
    let minutes = minutes.unwrap_or_else(|| super::prefs(app).focus.minutes).clamp(1, MOST);
    *state_of(app).focus.round.lock().unwrap() = Some(Round::start(minutes, SystemTime::now()));
    crate::alog!("afterglow: focus: {minutes} min");
    told(app);
    crate::signals::refresh(app);
    minutes
}

pub fn stop(app: &AppHandle) {
    let was = state_of(app).focus.round.lock().unwrap().take();
    if was.is_some() {
        crate::alog!("afterglow: focus stopped");
        told(app);
        crate::signals::refresh(app);
    }
}

fn pause(app: &AppHandle, on: bool) {
    let now = SystemTime::now();
    if let Some(r) = state_of(app).focus.round.lock().unwrap().as_mut() {
        match (on, r.end) {
            (true, End::At(_)) => r.end = End::Paused(r.left(now)),
            (false, End::Paused(left)) => r.end = End::At(now + left),
            _ => {}
        }
    }
    told(app);
    crate::signals::refresh(app);
}

/// The key: start one, or pause and go on
pub fn key(app: &AppHandle) {
    match round(app) {
        None => {
            begin(app, None);
        }
        Some(r) => pause(app, r.running()),
    }
}

pub fn act(app: &AppHandle, what: &str) -> Result<Value, String> {
    match what {
        "start" => {
            begin(app, None);
        }
        "pause" => pause(app, true),
        "go" => pause(app, false),
        "stop" => stop(app),
        "end" => sweep(app, GREEN), // "try it" on the page
        _ => return Err(format!("focus can't {what}")),
    }
    Ok(Value::Null)
}

pub fn start_timer(app: &AppHandle, minutes: u64, name: &str) {
    let total = mins(minutes.clamp(1, MOST));
    let name: String = name.chars().filter(|c| !c.is_control()).take(24).collect();
    *state_of(app).focus.timer.lock().unwrap() = Some(Timer { name, end: SystemTime::now() + total, total, rang: false });
    crate::alog!("afterglow: timer: {minutes} min");
    told(app);
}

pub fn stop_timer(app: &AppHandle) {
    *state_of(app).focus.timer.lock().unwrap() = None;
    told(app);
}

// ---- the light at the end ----

/// The monitors light may show on now (none under a fullscreen app, the lock screen, a rest)
fn lit_screens(app: &AppHandle) -> Vec<screens::Screen> {
    if crate::platform::session_locked() || crate::platform::fullscreen_app_in_front() || crate::host::resting_now(app) {
        return Vec::new();
    }
    screens::all(app)
}

/// Light passes along the bottom of every monitor, 2.4 s
fn sweep(app: &AppHandle, colour: [u8; 3]) {
    if afterglow_native::motion::reduced() {
        return glow(app, colour);
    }
    let c = colour.map(|c| c as f32);
    along(app, 2.4, move |w, d, t| {
        // (its tail leaves the far end too)
        let at = (w as f32 + 460.0 * d) * t / 2.4;
        (toolart::sweep(w, d, at, c), 1.0)
    });
}

/// The bottom of every monitor glows once, 3 s
fn glow(app: &AppHandle, colour: [u8; 3]) {
    let c = colour.map(|c| c as f32);
    along(app, 3.0, move |w, d, t| {
        let a = if t < 0.6 { t / 0.6 } else { (1.0 - (t - 0.6) / 2.4).max(0.0) };
        (toolart::edge_glow(w, d, c), a * a * (3.0 - 2.0 * a))
    });
}

/// Something along the bottom of every monitor for `secs`: `draw` makes it
/// for a width and scale at a moment, with how much of it shows
fn along(app: &AppHandle, secs: f32, draw: impl Fn(u32, f32, f32) -> (toolart::Art, f32) + Send + 'static) {
    let list = lit_screens(app);
    let app = app.clone();
    std::thread::spawn(move || {
        let t0 = std::time::Instant::now();
        loop {
            let t = t0.elapsed().as_secs_f32();
            if t >= secs {
                break;
            }
            for (i, s) in list.iter().enumerate() {
                let (x, y, w, h) = s.area;
                let (art, a) = draw(w, s.scale as f32, t);
                glass::with(&app, |g| g.put(glass::SWEEP + i as u32, glass::picture(x, y + h as i32 - art.h as i32, art, a)));
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        glass::with(&app, |g| (0..list.len()).for_each(|i| g.drop_pane(glass::SWEEP + i as u32)));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(secs: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_800_000_000 + secs)
    }

    #[test]
    fn four_rounds_then_a_long_break_then_done() {
        let p = Prefs::default();
        let mut r = Round::start(25, at(0));
        let mut seen = vec![(r.phase, r.n, r.total.as_secs() / 60)];
        while let Some(next) = r.next(&p, at(0)) {
            r = next;
            seen.push((r.phase, r.n, r.total.as_secs() / 60));
        }
        use Phase::*;
        assert_eq!(seen, [(Focus, 1, 25), (Break, 1, 5), (Focus, 2, 25), (Break, 2, 5), (Focus, 3, 25), (Break, 3, 5), (Focus, 4, 25), (Break, 4, 15)]);
    }

    #[test]
    fn without_the_long_break_it_goes_round() {
        let p = Prefs { long: false, rest: 10, ..Prefs::default() };
        let fourth = Round { n: 4, ..Round::start(45, at(0)) };
        let rest = fourth.next(&p, at(0)).unwrap();
        assert_eq!((rest.phase, rest.total), (Phase::Break, mins(10)));
        let again = rest.next(&p, at(0)).unwrap();
        assert_eq!((again.phase, again.n, again.total), (Phase::Focus, 1, mins(45)));
    }

    #[test]
    fn the_time_left_reads_as_a_clock() {
        assert_eq!(clock(mins(25)), "25:00");
        assert_eq!(clock(Duration::from_millis(1_496_200)), "24:57");
        assert_eq!(clock(mins(65)), "1:05:00");
        assert_eq!(clock(Duration::ZERO), "00:00");
    }

    #[test]
    fn a_paused_round_keeps_what_was_left() {
        let mut r = Round::start(25, at(0));
        assert_eq!(r.left(at(60)), mins(24));
        r.end = End::Paused(r.left(at(60)));
        assert_eq!(r.left(at(5000)), mins(24));
        // over is never less than nothing
        assert_eq!(Round::start(1, at(0)).left(at(500)), Duration::ZERO);
    }
}
