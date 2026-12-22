// The signal bus: signals come in, reactions go out to the wallpapers.
//
// A signal says something happened in some app:
//   { "source": "whatsapp", "kind": "new" }                 a message arrived
//   { "source": "gmail", "kind": "unread", "count": 14 }    how many are waiting
//   { "source": "whatsapp", "kind": "clear" }               none waiting any more
//   { "source": "test", "kind": "flash" }                   a quick flash
//   optional: "colour": "#rrggbb" (else the app's own colour, see COLOURS),
//             "afterglow": seconds the pulse takes to fade (default 4)
//
// Each app is allowed or blocked, and can change what its signals do
// (Settings → apps, apps.rs); the defaults:
//   new    -> pulse in the app's colour
//   unread -> count: the total waiting across all apps
//   clear  -> that app's count back to 0
//   flash  -> flash
// Reactions go to every wallpaper window as a "reaction" event
// ({ "type": "pulse" | "count" | "flash" | "lanterns", ... }); each wallpaper
// does what it can with them (src/wallpapers/catalog.js lists which).
//
// Lanterns: so nothing is missed when you weren't looking. Every app with
// something waiting gets a lantern: a jelly that stays lit in its colour
// until the count goes back to 0, or until you rest the cursor on it
// ("seen", dismiss_lantern). An app that only says "new" (a script) keeps
// its lantern until it's seen or cleared. Bringing the app forward counts as
// seeing it too (opened.rs). Sent as the whole list on every
// change ({ "type": "lanterns", items: [{ source, colour }] }).
//
// A lantern means something waits for you, so a finished job (jobs.rs) has
// none on the wallpaper: it pulses, and stays in the waiting list.
//
// One event, one light: a coding agent's own app can notify about what its
// job just reported. Such a notification is the job's (`Echo`): it doesn't
// pulse, light a lantern or count.
//
// Away: pulses and flashes that arrive while you can't see them (every
// monitor's wallpaper paused or hidden, or no input for AWAY_SECS), or during
// Do Not Disturb when the user wants that quiet, are held
// and replayed one after another when you're back (replay_missed, called
// each second by the host's pause loop).
//
// Quiet (hover.rs): AfterGlow shows the wallpaper and nothing else. No
// lanterns, a count of 0, and pulses and flashes are dropped (outcome
// "quiet"); counts still update underneath, so what's waiting lights up
// again when quiet ends.
//
// Signals come from the Settings window's simulator (send_signal), the
// local endpoint (endpoint.rs) and the connectors.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::{apps, host};

#[derive(Deserialize, Clone, Debug)]
pub struct Signal {
    pub source: String,
    pub kind: String,
    #[serde(default)]
    pub count: Option<u32>,
    #[serde(default)]
    pub colour: Option<String>,
    #[serde(default)]
    pub afterglow: Option<f32>,
    /// "new" only: false = a pulse and nothing more (no lantern left lit),
    /// for things that aren't waiting for you (a song change, a friend online)
    #[serde(default)]
    pub linger: Option<bool>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Reaction {
    Pulse { colour: [u8; 3], afterglow: f32, source: String },
    Count { n: u32 },
    Flash,
    Lanterns { items: Vec<Lantern> },
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Lantern {
    pub source: String,
    pub colour: [u8; 3],
    /// Jobs: needs, done, failed (or running, on edge only); apps: ""
    pub kind: &'static str,
}

/// No keyboard or mouse input for this long counts as away (the
/// AFTERGLOW_AWAY_SECS environment variable overrides it, for testing)
const AWAY_SECS: f64 = 120.0;
pub fn away_secs() -> f64 {
    std::env::var("AFTERGLOW_AWAY_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(AWAY_SECS)
}
/// At most this many held reactions are replayed
const MISSED_MAX: usize = 12;

/// Unread counts per app, lanterns and held reactions (Tauri's `manage`)
#[derive(Default)]
pub struct Bus {
    unread: Mutex<BTreeMap<String, u32>>,
    /// apps that said "new" without a count: lit until seen or cleared
    pending: Mutex<BTreeSet<String>>,
    /// the count an app had when its lantern was seen (hovered); it lights
    /// again only when the count goes above that
    seen: Mutex<BTreeMap<String, u32>>,
    /// pulses and flashes held back: you were away, or Do Not Disturb was on
    missed: Mutex<Vec<Missed>>,
    /// notifications that only repeat what an agent's job said, per app
    echoes: Mutex<BTreeMap<String, Echo>>,
    /// the latest signals and what became of each (Settings → activity)
    activity: Mutex<VecDeque<Activity>>,
    /// the next activity entry's number
    next_id: AtomicU64,
}

/// A reaction held for later, and its line on the activity page
struct Missed {
    at: Instant,
    source: String,
    reaction: Reaction,
    entry: u64,
}

/// An agent's job and its app's notification this close together are the same
/// event (notifications are read every 2 s, and either can be first)
const SAME_EVENT: Duration = Duration::from_secs(10);

/// Tells an app's notifications apart from what its agent's job already said
#[derive(Default)]
struct Echo {
    /// when a job of this agent last asked something or ended
    told: Option<Instant>,
    /// the app's latest notification, in case the job's report comes after it
    fresh: Option<Fresh>,
    /// how many of the app's waiting notifications are a job's (not counted)
    hidden: u32,
}

/// A notification, and how the app's lantern was before it
#[derive(Clone, Copy, PartialEq, Debug)]
struct Fresh {
    at: Instant,
    /// how much the count went up with it
    rise: u32,
    seen: Option<u32>,
    pending: bool,
}

impl Echo {
    fn just_told(&self, now: Instant) -> bool {
        self.told.is_some_and(|at| now.duration_since(at) < SAME_EVENT)
    }

    /// The app has `n` waiting; `shown` were counted until now. Returns how
    /// many to count: all but the ones that are a job's.
    fn count(&mut self, shown: u32, n: u32, now: Instant) -> u32 {
        let rise = n.saturating_sub(shown + self.hidden);
        if self.just_told(now) {
            self.hidden += rise;
        } else if let Some(f) = self.fresh.as_mut() {
            f.rise += rise;
        }
        self.hidden = self.hidden.min(n);
        n - self.hidden
    }

    /// A job reported. Returns the notification that came just before it,
    /// to be taken back.
    fn told(&mut self, now: Instant) -> Option<Fresh> {
        self.told = Some(now);
        let f = self.fresh.take().filter(|f| now.duration_since(f.at) < SAME_EVENT)?;
        self.hidden += f.rise;
        Some(f)
    }
}

/// One signal, for the activity page (debugging: which app triggered what,
/// when, and what AfterGlow did with it)
#[derive(Serialize, Clone, Debug)]
pub struct Activity {
    id: u64,
    /// Unix time, milliseconds
    pub at: u64,
    pub source: String,
    /// new, unread, clear or flash
    pub kind: String,
    pub count: Option<u32>,
    /// what became of it: pulse, flash, counted, blocked, held-away,
    /// held-dnd, replayed, missed (too many were held), dropped (the app
    /// was blocked while it was held) or job (a job already said it)
    pub outcome: &'static str,
    /// a pulse's colour, "#rrggbb", else ""
    pub colour: String,
}
const ACTIVITY_MAX: usize = 500;

fn record(app: &AppHandle, source: &str, kind: &str, count: Option<u32>, outcome: &'static str, colour: String) -> u64 {
    let at = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let bus = app.state::<Bus>();
    let id = bus.next_id.fetch_add(1, Ordering::Relaxed);
    let mut log = bus.activity.lock().unwrap();
    log.push_back(Activity { id, at, source: source.to_string(), kind: kind.to_string(), count, outcome, colour });
    while log.len() > ACTIVITY_MAX {
        log.pop_front();
    }
    id
}

/// A held signal was replayed or dropped: its line says so (no second line,
/// which counted the message twice)
fn settle(app: &AppHandle, id: u64, outcome: &'static str) {
    if let Some(e) = app.state::<Bus>().activity.lock().unwrap().iter_mut().find(|e| e.id == id) {
        e.outcome = outcome;
    }
}

/// The activity page's colour for a reaction
fn colour_of(r: &Reaction) -> String {
    match r {
        Reaction::Pulse { colour: c, .. } => format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]),
        _ => String::new(),
    }
}

/// Keep a pulse or flash for later (replay_missed)
fn hold(app: &AppHandle, sig: &Signal, source: &str, reaction: Reaction, why: &'static str) {
    let bus = app.state::<Bus>();
    let full = bus.missed.lock().unwrap().len() >= MISSED_MAX;
    let entry = record(app, source, &sig.kind, sig.count, if full { "missed" } else { why }, colour_of(&reaction));
    crate::alog!("afterglow: signal -> {reaction:?} {}", if full { "missed: too many held" } else { why });
    if !full {
        bus.missed.lock().unwrap().push(Missed { at: Instant::now(), source: source.to_string(), reaction, entry });
    }
}

/// Do Not Disturb is on, and the user wants it quiet then
fn quiet(app: &AppHandle) -> bool {
    app.state::<host::Host>().settings.lock().unwrap().quiet_dnd && crate::platform::do_not_disturb()
}

/// The activity page: newest first
#[tauri::command]
pub fn activity_log(app: AppHandle) -> Vec<Activity> {
    app.state::<Bus>().activity.lock().unwrap().iter().rev().cloned().collect()
}

#[tauri::command]
pub fn clear_activity(app: AppHandle) {
    app.state::<Bus>().activity.lock().unwrap().clear();
}

impl Bus {
    /// How many are waiting per app, blocked ones too
    pub fn unread(&self) -> BTreeMap<String, u32> {
        self.unread.lock().unwrap().clone()
    }
}

/// How many are waiting in all (the jellies): not blocked apps, nor those
/// whose count is switched off. 0 while quiet or while a focus round holds them.
pub fn total(app: &AppHandle) -> u32 {
    if crate::hover::quiet(app) {
        return 0;
    }
    // (they wait for the break of a focus round)
    if crate::tools::focus::holding(app) {
        return 0;
    }
    let mut n = 0;
    for (source, waiting) in app.state::<Bus>().unread() {
        let a = apps::get(app, &source);
        if !a.blocked && a.count {
            n += waiting;
        }
    }
    n
}

/// An app was blocked: nothing of it stays lit or held for later
pub fn drop_waiting(app: &AppHandle, source: &str) {
    let bus = app.state::<Bus>();
    bus.pending.lock().unwrap().remove(source);
    let mut dropped = Vec::new();
    bus.missed.lock().unwrap().retain(|m| {
        if m.source == source {
            dropped.push(m.entry);
        }
        m.source != source
    });
    for entry in dropped {
        settle(app, entry, "dropped");
    }
}

/// An agent's job asked something or ended (jobs.rs): its app's notification
/// about that is the same event. One that comes next is left out (process);
/// one that came just before is taken back here.
pub fn agent_told(app: &AppHandle, source: &str) {
    let bus = app.state::<Bus>();
    let Some(f) = bus.echoes.lock().unwrap().entry(source.to_string()).or_default().told(Instant::now()) else { return };
    if let Some(n) = bus.unread.lock().unwrap().get_mut(source) {
        *n = n.saturating_sub(f.rise);
    }
    if !f.pending {
        bus.pending.lock().unwrap().remove(source);
    }
    match f.seen {
        Some(n) => bus.seen.lock().unwrap().insert(source.to_string(), n),
        None => bus.seen.lock().unwrap().remove(source),
    };
    // its pulse, if that's still held
    let mut same = Vec::new();
    bus.missed.lock().unwrap().retain(|m| {
        let echo = m.source == source && m.at >= f.at;
        if echo {
            same.push(m.entry);
        }
        !echo
    });
    if !same.is_empty() && crate::tools::focus::holding(app) {
        crate::tools::focus::held_fewer(app, same.len() as u32);
    }
    for entry in same {
        settle(app, entry, "job");
    }
    crate::alog!("afterglow: {source}'s notification was its job's");
    refresh(app);
}

/// An app's choices changed: bring the wallpapers up to date
pub fn refresh(app: &AppHandle) {
    emit_lanterns(app);
    host::emit_to_walls(app, "reaction", Reaction::Count { n: total(app) });
}

/// Check a signal and turn it into reactions.
pub fn handle(app: &AppHandle, sig: Signal) -> Result<(), String> {
    process(app, sig, true)
}

/// The same for a try-out (the tray, the simulator): the app isn't
/// remembered as heard from
pub fn handle_test(app: &AppHandle, sig: Signal) -> Result<(), String> {
    process(app, sig, false)
}

fn process(app: &AppHandle, sig: Signal, real: bool) -> Result<(), String> {
    let source = sig.source.trim().to_ascii_lowercase();
    if !apps::valid_source(&source) {
        return Err("source: 1-32 letters, digits, - _ .".into());
    }
    let bus = app.state::<Bus>();
    if real && source != "simulator" && (sig.kind == "new" || (sig.kind == "unread" && sig.count.unwrap_or(0) > 0)) {
        apps::heard(app, &source, sig.kind == "new");
    }
    // What the user chose for this app (Settings → apps)
    let chosen = apps::get(app, &source);
    if chosen.blocked && (sig.kind == "new" || sig.kind == "flash") {
        crate::alog!("afterglow: signal from {source} ignored: blocked");
        record(app, &source, &sig.kind, None, "blocked", String::new());
        return Ok(());
    }
    if sig.kind == "new" && sig.linger != Some(false) {
        let now = Instant::now();
        let seen = bus.seen.lock().unwrap().get(&source).copied();
        let pending = bus.pending.lock().unwrap().contains(&source);
        let mut echoes = bus.echoes.lock().unwrap();
        let echo = echoes.entry(source.clone()).or_default();
        if echo.just_told(now) {
            drop(echoes);
            record(app, &source, &sig.kind, sig.count, "job", String::new());
            return Ok(());
        }
        echo.fresh = Some(Fresh { at: now, rise: 0, seen, pending });
    }
    let reaction = match sig.kind.as_str() {
        "new" => {
            let reaction = match chosen.on_new.as_str() {
                "flash" => Reaction::Flash,
                _ => {
                    let colour = match (&sig.colour, apps::parse_colour(&chosen.colour)) {
                        (Some(c), None) => apps::parse_colour(c).ok_or("colour: #rrggbb")?,
                        _ => chosen.colour_for(&source),
                    };
                    let afterglow = sig.afterglow.unwrap_or(4.0).clamp(0.5, 30.0);
                    Reaction::Pulse { colour, afterglow, source: source.clone() }
                }
            };
            // no count from this app (a script, the simulator): its lantern
            // stays lit until it's seen or cleared
            let unread = bus.unread.lock().unwrap().get(&source).copied().unwrap_or(0);
            if sig.linger != Some(false) && unread == 0 {
                bus.pending.lock().unwrap().insert(source.clone());
                bus.seen.lock().unwrap().remove(&source);
            } else if sig.linger != Some(false) {
                // something new from an app whose waiting ones were all seen
                // (a notification replaced by a new one keeps the count the
                // same): its lantern lights again
                if let Some(seen) = bus.seen.lock().unwrap().get_mut(&source) {
                    if *seen >= unread {
                        *seen = unread - 1;
                    }
                }
            }
            reaction
        }
        "unread" => {
            let n = sig.count.ok_or("unread needs a count")?.min(9999);
            let shown = bus.unread.lock().unwrap().get(&source).copied().unwrap_or(0);
            // (without those that are a job's)
            let n = bus.echoes.lock().unwrap().entry(source.clone()).or_default().count(shown, n, Instant::now());
            bus.unread.lock().unwrap().insert(source.clone(), n);
            // read down below what was seen: the next rise lights it again
            if let Some(s) = bus.seen.lock().unwrap().get_mut(&source) {
                *s = (*s).min(n);
            }
            if n == 0 {
                bus.pending.lock().unwrap().remove(&source);
            }
            Reaction::Count { n: total(app) }
        }
        "clear" => {
            bus.unread.lock().unwrap().remove(&source);
            bus.pending.lock().unwrap().remove(&source);
            bus.seen.lock().unwrap().remove(&source);
            if let Some(echo) = bus.echoes.lock().unwrap().get_mut(&source) {
                (echo.hidden, echo.fresh) = (0, None);
            }
            Reaction::Count { n: total(app) }
        }
        "flash" => Reaction::Flash,
        other => return Err(format!("kind: new, unread, clear or flash (got {other})")),
    };
    if chosen.blocked {
        // recorded (it shows if you unblock the app), nothing drawn
        record(app, &source, &sig.kind, sig.count, "blocked", String::new());
        return Ok(());
    }
    if sig.kind != "flash" {
        emit_lanterns(app);
    }
    // Quiet: the wallpaper and nothing else
    if matches!(reaction, Reaction::Pulse { .. } | Reaction::Flash) && crate::hover::quiet(app) {
        record(app, &source, &sig.kind, sig.count, "quiet", colour_of(&reaction));
        return Ok(());
    }
    if sig.kind == "new" && sig.linger != Some(false) {
        crate::edge::pop(app, &source);
    }
    // Pulses and flashes wait while Do Not Disturb is on or you're away, and
    // are replayed after (counts and lanterns still update)
    if matches!(reaction, Reaction::Pulse { .. } | Reaction::Flash) {
        let why = if quiet(app) { Some("held-dnd") } else if crate::tools::focus::holding(app) { Some("held-focus") } else if !watching(app) { Some("held-away") } else { None };
        if let Some(why) = why {
            if why == "held-focus" {
                crate::tools::focus::held_one(app);
            }
            hold(app, &sig, &source, reaction, why);
            return Ok(());
        }
    }
    crate::alog!("afterglow: signal -> {reaction:?}");
    let outcome = match &reaction {
        Reaction::Pulse { .. } => "pulse",
        Reaction::Flash => "flash",
        _ => "counted",
    };
    record(app, &source, &sig.kind, sig.count, outcome, colour_of(&reaction));
    host::emit_to_walls(app, "reaction", reaction);
    Ok(())
}

/// A job lit up (jobs.rs): a pulse in its colour, held like any other while
/// you're away. `name` is for the activity page.
pub fn announce(app: &AppHandle, source: &str, name: &str, colour: [u8; 3]) {
    emit_lanterns(app);
    let reaction = Reaction::Pulse { colour, afterglow: 4.0, source: source.into() };
    let sig = Signal { source: name.into(), kind: "new".into(), count: None, colour: None, afterglow: None, linger: None };
    if crate::hover::quiet(app) {
        record(app, name, "new", None, "quiet", colour_of(&reaction));
        return;
    }
    if quiet(app) {
        return hold(app, &sig, name, reaction, "held-dnd");
    }
    if !watching(app) {
        return hold(app, &sig, name, reaction, "held-away");
    }
    crate::alog!("afterglow: a job -> pulse");
    record(app, name, "new", None, "pulse", colour_of(&reaction));
    host::emit_to_walls(app, "reaction", reaction);
}

// ---- lanterns ----

/// The lanterns to show: none while quiet, and only jobs' while a focus round
/// holds messages (a job that needs you is part of the work)
pub fn lanterns(app: &AppHandle) -> Vec<Lantern> {
    if crate::hover::quiet(app) {
        return Vec::new();
    }
    let mut all = waits_for_you(all_lanterns(app));
    if crate::tools::focus::holding(app) {
        all.retain(|l| l.source.starts_with(crate::jobs::PREFIX));
    }
    all
}

/// A finished job wants nothing from you: it had its pulse
pub fn waits_for_you(mut all: Vec<Lantern>) -> Vec<Lantern> {
    all.retain(|l| l.kind != "done");
    all
}

/// The waiting list: every app with something waiting that hasn't been seen,
/// in its colour (a blocked app isn't in it), and every job with news,
/// finished ones too.
pub fn all_lanterns(app: &AppHandle) -> Vec<Lantern> {
    let bus = app.state::<Bus>();
    let unread = bus.unread.lock().unwrap().clone();
    let pending = bus.pending.lock().unwrap().clone();
    let seen = bus.seen.lock().unwrap().clone();
    let mut sources: BTreeSet<String> = unread.iter().filter(|(s, n)| **n > seen.get(*s).copied().unwrap_or(0)).map(|(s, _)| s.clone()).collect();
    sources.extend(pending);
    sources
        .into_iter()
        .filter_map(|source| {
            let chosen = apps::get(app, &source);
            if chosen.blocked {
                return None;
            }
            let colour = chosen.colour_for(&source);
            Some(Lantern { source, colour, kind: "" })
        })
        .chain(crate::jobs::lanterns(app))
        .collect()
}

/// Tell the wallpapers who is waiting, if that changed. Called on every
/// signal and job event, and most of those leave the list as it was (4,600
/// sends in 17 hours on the owner's PC, each waking every wallpaper page).
/// The walls get the list when they open (nativewall::open).
pub fn emit_lanterns(app: &AppHandle) {
    static SENT: Mutex<Option<Vec<Lantern>>> = Mutex::new(None);
    crate::edge::nudge(app);
    let items = lanterns(app);
    {
        let mut sent = SENT.lock().unwrap();
        if sent.as_ref() == Some(&items) {
            return;
        }
        *sent = Some(items.clone());
    }
    host::emit_to_walls(app, "reaction", Reaction::Lanterns { items });
}

/// The walls or a strip: you rested the cursor on this app's lantern
#[tauri::command]
pub fn dismiss_lantern(app: AppHandle, source: String) {
    if source.starts_with(crate::jobs::PREFIX) {
        crate::jobs::seen(&app, &source);
        emit_lanterns(&app);
        return;
    }
    let bus = app.state::<Bus>();
    bus.pending.lock().unwrap().remove(&source);
    let n = bus.unread.lock().unwrap().get(&source).copied().unwrap_or(0);
    bus.seen.lock().unwrap().insert(source.clone(), n);
    crate::alog!("afterglow: lantern {source} seen");
    emit_lanterns(&app);
}

/// A hover corner: everything waiting counts as seen. Returns how many were lit.
pub fn dismiss_all(app: &AppHandle) -> usize {
    let lit = all_lanterns(app);
    let bus = app.state::<Bus>();
    for l in &lit {
        if l.source.starts_with(crate::jobs::PREFIX) {
            crate::jobs::seen(app, &l.source);
            continue;
        }
        bus.pending.lock().unwrap().remove(&l.source);
        let n = bus.unread.lock().unwrap().get(&l.source).copied().unwrap_or(0);
        bus.seen.lock().unwrap().insert(l.source.clone(), n);
    }
    crate::alog!("afterglow: all {} lanterns seen", lit.len());
    emit_lanterns(app);
    lit.len()
}

// ---- away ----

/// Can you see the wallpaper? Some monitor's wallpaper is showing (not
/// paused or hidden behind windows) and you've touched the keyboard or
/// mouse in the last AWAY_SECS.
pub fn watching(app: &AppHandle) -> bool {
    let host = app.state::<host::Host>();
    let flags = host.last_paused.lock().unwrap();
    let showing = flags.is_empty() || flags.values().any(|f| f.iter().any(|p| !p));
    drop(flags);
    // the screensaver shows new messages as they come when it's set to
    if crate::screensaver::live_pulses(app) {
        return true;
    }
    showing && crate::platform::idle_seconds() < away_secs()
}

/// Each second (host's pause loop): once you're back, replay what you
/// missed, one after another, so the first thing you see is what happened
pub fn replay_missed(app: &AppHandle) {
    let bus = app.state::<Bus>();
    if bus.missed.lock().unwrap().is_empty() || !watching(app) || quiet(app) || crate::hover::quiet(app) || crate::tools::focus::holding(app) {
        return;
    }
    let held: Vec<Missed> = std::mem::take(&mut *bus.missed.lock().unwrap());
    crate::alog!("afterglow: you're back: replaying {} missed", held.len());
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(800));
        for m in held {
            settle(&app, m.entry, "replayed");
            host::emit_to_walls(&app, "reaction", m.reaction);
            std::thread::sleep(Duration::from_millis(1400));
        }
    });
}

/// The Settings window's simulator
#[tauri::command]
pub fn send_signal(app: AppHandle, signal: Signal) -> Result<(), String> {
    handle_test(&app, signal)
}

/// The Settings status bar: how many are waiting, per app (not blocked ones)
#[tauri::command]
pub fn unread_by_app(app: AppHandle) -> BTreeMap<String, u32> {
    app.state::<Bus>().unread().into_iter().filter(|(s, _)| !apps::get(&app, s).blocked).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn a_finished_job_has_no_lantern() {
        let l = |source: &str, kind| Lantern { source: source.into(), colour: [0, 0, 0], kind };
        let left = waits_for_you(vec![l("slack", ""), l("job:a", "needs"), l("job:b", "done"), l("job:c", "failed")]);
        assert_eq!(left.iter().map(|l| l.source.as_str()).collect::<Vec<_>>(), ["slack", "job:a", "job:c"]);
    }

    #[test]
    fn a_notification_right_after_the_jobs_report_is_not_counted() {
        let (mut e, t) = (Echo::default(), Instant::now());
        // one real message waits
        assert_eq!(e.count(0, 1, t), 1);
        assert_eq!(e.told(t + s(1)), None);
        assert!(e.just_told(t + s(3)));
        assert_eq!(e.count(1, 2, t + s(3)), 1);
        // the next one, later, is the app's own
        assert!(!e.just_told(t + s(30)));
        assert_eq!(e.count(1, 3, t + s(30)), 2);
        // all read
        assert_eq!(e.count(2, 0, t + s(40)), 0);
        assert_eq!(e.count(0, 1, t + s(50)), 1);
    }

    #[test]
    fn a_notification_right_before_the_jobs_report_is_taken_back() {
        let (mut e, t) = (Echo::default(), Instant::now());
        let before = Fresh { at: t, rise: 0, seen: Some(1), pending: false };
        e.fresh = Some(before);
        assert_eq!(e.count(1, 2, t), 2);
        assert_eq!(e.told(t + s(2)), Some(Fresh { rise: 1, ..before }));
        // shown is 1 again, and the same count from the app changes nothing
        assert_eq!(e.count(1, 2, t + s(60)), 1);
        // an old one is the app's own
        e.fresh = Some(Fresh { at: t + s(60), ..before });
        assert_eq!(e.told(t + s(90)), None);
    }
}
