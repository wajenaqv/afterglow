// Jobs: long work on this computer (a build, a render, a coding agent) that
// says when it's done, failed or needs you. Off until switched on
// (Settings → jobs).
//
//   POST /job  {"id":"build-1","name":"cargo","state":"start"}
//   states: start, needs (waiting for you), done, failed, end (forget it)
//   POST /hook/claude   Claude Code's own hook events (claude.rs)
//   POST /hook/<agent>  the other coding agents' (agents.rs)
//
// A running job shows nothing on the wallpaper (edge has a dim drifting
// light) and can keep the computer awake. One that's done, failed or needs
// you becomes a lantern ("job:<id>") with a pulse, like an app with something
// waiting, until it's seen or goes on. Work shorter than `after` seconds ends
// quietly: you were there. Being asked something only lights after GRACE, for
// the same reason.
//
// A question nobody answers: after ASK_AFTER the pet steps out above the
// windows for a moment (petpop.rs), at most ASK_TIMES per question.
//
// A job's window: the first reports of a job say which window they came
// from (platform::window_of_peer), so a click on its pet can bring that
// window forward (`open`).
//
// Kept in memory only: an id, a name (a program or folder), a state, a window.

use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::host::Host;
use crate::platform::{self, Home};
use crate::signals::{self, Lantern};
use crate::settings;

pub const PREFIX: &str = "job:";
/// "Say so only when it took at least" (seconds)
pub const AFTER: &[u32] = &[0, 10, 30, 120];
const GRACE: Duration = Duration::from_secs(4);
/// A coding agent that went silent (interrupted, its window closed)
const AGENT_SILENT: Duration = Duration::from_secs(45 * 60);
/// A job that never reported its end
const FORGET: Duration = Duration::from_secs(12 * 3600);
const MAX: usize = 30;
/// A question waits this long before the pet steps out for it, this long
/// between two times, and it steps out this often for one question
const ASK_AFTER: Duration = Duration::from_secs(45);
const ASK_AGAIN: Duration = Duration::from_secs(90);
const ASK_TIMES: u8 = 3;
/// How many of a job's reports are asked where they came from
const LOOKS: u8 = 3;

const DONE: [u8; 3] = [0x33, 0xff, 0x99];
const FAILED: [u8; 3] = [0xff, 0x46, 0x3c];
const NEEDS: [u8; 3] = [0xff, 0xb4, 0x32];
const RUNNING: [u8; 3] = [0xbe, 0xe1, 0xff];

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Prefs {
    pub on: bool,
    /// A running job keeps the computer awake
    pub awake: bool,
    /// Shorter work than this ends quietly (seconds)
    pub after: u32,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { on: false, awake: true, after: 30 }
    }
}

impl Prefs {
    pub fn tidy(mut self) -> Self {
        if !AFTER.contains(&self.after) {
            self.after = 30;
        }
        self
    }
}

#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Running,
    Needs,
    Done,
    Failed,
}

impl State {
    fn word(self) -> &'static str {
        match self {
            State::Running => "running",
            State::Needs => "needs",
            State::Done => "done",
            State::Failed => "failed",
        }
    }
    fn colour(self) -> [u8; 3] {
        match self {
            State::Running => RUNNING,
            State::Needs => NEEDS,
            State::Done => DONE,
            State::Failed => FAILED,
        }
    }
}

/// What a job reports
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Report {
    Start,
    /// Still at it: answered, or just working (agents only)
    Going,
    Needs,
    Done,
    Failed,
    End,
}

#[derive(Clone, Debug)]
struct Job {
    id: String,
    name: String,
    state: State,
    started: Instant,
    /// When it last reported something
    heard: Instant,
    /// When it got into this state
    since: Instant,
    /// It's a lantern now
    lit: bool,
    /// Needs you, and its lantern was seen: stays dark
    seen: bool,
    agent: bool,
    /// The window it reports from, and how often that was looked for
    home: Option<Home>,
    looked: u8,
    /// How often the pet stepped out for this question, and when last
    asked: u8,
    asked_at: Option<Instant>,
}

#[derive(Default)]
pub struct Jobs {
    list: Mutex<Vec<Job>>,
}

/// Take in a report. True: this job just lit up.
fn apply(list: &mut Vec<Job>, id: &str, name: &str, agent: bool, report: Report, after: Duration, now: Instant) -> bool {
    let at = list.iter().position(|j| j.id == id);
    if report == Report::End {
        if let Some(i) = at {
            list.remove(i);
        }
        return false;
    }
    let known = at.is_some();
    let i = match at {
        Some(i) => i,
        // an agent whose start was never heard: how long it worked isn't known
        None if agent && matches!(report, Report::Done | Report::Failed) => return false,
        None => {
            if list.len() >= MAX {
                list.remove(0);
            }
            list.push(Job { id: id.into(), name: name.into(), state: State::Running, started: now, heard: now, since: now, lit: false, seen: false, agent, home: None, looked: 0, asked: 0, asked_at: None });
            list.len() - 1
        }
    };
    let j = &mut list[i];
    j.heard = now;
    if !name.is_empty() {
        j.name = name.into();
    }
    match report {
        Report::Start => {
            (j.state, j.started, j.since, j.lit) = (State::Running, now, now, false);
        }
        // reports can overtake each other: after it ended this is an old one
        Report::Going if j.state == State::Needs => {
            (j.state, j.since, j.lit) = (State::Running, now, false);
        }
        Report::Needs if matches!(j.state, State::Running) => {
            // lights after GRACE (due)
            (j.state, j.since, j.seen) = (State::Needs, now, false);
            (j.asked, j.asked_at) = (0, None);
        }
        Report::Done | Report::Failed if matches!(j.state, State::Running | State::Needs) => {
            // (a job first heard of at its end is meant to be shown)
            if known && now.duration_since(j.started) < after {
                list.remove(i);
                return false;
            }
            j.state = if report == Report::Done { State::Done } else { State::Failed };
            (j.since, j.lit) = (now, true);
            return true;
        }
        _ => {}
    }
    false
}

/// As time passes: who has waited for you long enough to light up, and drop
/// what's been forgotten. Returns (ids that lit up, anything dropped).
fn due(list: &mut Vec<Job>, now: Instant) -> (Vec<String>, bool) {
    let before = list.len();
    list.retain(|j| {
        let silent = now.duration_since(j.heard);
        silent < FORGET && !(j.agent && j.state == State::Running && silent >= AGENT_SILENT)
    });
    let mut lit = Vec::new();
    for j in list.iter_mut() {
        if j.state == State::Needs && !j.lit && now.duration_since(j.since) >= GRACE && !j.seen {
            j.lit = true;
            lit.push(j.id.clone());
        }
    }
    (lit, list.len() != before)
}

/// The questions nobody answered, when one has waited long enough for the
/// pet to step out (again): every job that still asks (id, name), each
/// counted as asked. None while nothing is due. A question whose own window
/// is in front (`front`) isn't due: you're looking at it.
fn ask_again(list: &mut [Job], now: Instant, front: isize) -> Vec<(String, String)> {
    let asks = |j: &Job| j.state == State::Needs && !j.seen && j.lit;
    let due = |j: &Job| {
        let waited = match j.asked_at {
            None => now.duration_since(j.since) >= ASK_AFTER,
            Some(at) => now.duration_since(at) >= ASK_AGAIN,
        };
        asks(j) && j.asked < ASK_TIMES && waited && !j.home.is_some_and(|h| h.0 == front)
    };
    if !list.iter().any(due) {
        return Vec::new();
    }
    let mut asking = Vec::new();
    for j in list.iter_mut().filter(|j| asks(j)) {
        // one stepping-out speaks for all of them
        (j.asked, j.asked_at) = (j.asked.saturating_add(1), Some(now));
        asking.push((j.id.clone(), j.name.clone()));
    }
    asking
}

/// For petpop.rs: see `ask_again`
pub fn unanswered(app: &AppHandle) -> Vec<(String, String)> {
    if !prefs(app).on {
        return Vec::new();
    }
    ask_again(&mut app.state::<Jobs>().list.lock().unwrap(), Instant::now(), platform::front_window())
}

/// Does any of these still ask for you?
pub fn still_asking(app: &AppHandle, ids: &[String]) -> bool {
    app.state::<Jobs>().list.lock().unwrap().iter().any(|j| j.state == State::Needs && !j.seen && ids.contains(&j.id))
}

/// A word the job's window title may have: an agent is named "Claude
/// <folder>", and editors put the folder in their title
fn hint(name: &str, agent: bool) -> &str {
    if agent { name.split_once(' ').map_or("", |(_, folder)| folder) } else { name }
}

/// Note the window a report came from (`port`: the other end of its
/// connection to the endpoint, still open), unless the job has one
fn find_home(app: &AppHandle, id: &str, port: u16) {
    let jobs = app.state::<Jobs>();
    let hint = {
        let mut list = jobs.list.lock().unwrap();
        let Some(j) = list.iter_mut().find(|j| j.id == id) else { return };
        if j.home.is_some() || j.looked >= LOOKS {
            return;
        }
        j.looked += 1;
        hint(&j.name, j.agent).to_string()
    };
    // (not while holding the list: this asks Windows about every process and window)
    if let Some(home) = platform::window_of_peer(port, &hint) {
        if let Some(j) = jobs.list.lock().unwrap().iter_mut().find(|j| j.id == id) {
            j.home = Some(home);
        }
    }
}

/// Its pet was clicked: bring the job's window forward. A question, or a
/// finished job, is seen with that. False when the window isn't known, has
/// gone, or Windows kept it back (its taskbar button flashes then).
pub fn open(app: &AppHandle, id: &str) -> bool {
    let home = app.state::<Jobs>().list.lock().unwrap().iter().find(|j| j.id == id).and_then(|j| j.home);
    signals::dismiss_lantern(app.clone(), format!("{PREFIX}{id}"));
    let came = home.is_some_and(platform::bring_forward);
    let how = match (home, came) {
        (None, _) => "its window isn't known",
        (Some(_), true) => "its window came forward",
        (Some(_), false) => "its window couldn't come forward",
    };
    crate::alog!("afterglow: job opened: {how}");
    came
}

fn prefs(app: &AppHandle) -> Prefs {
    app.state::<Host>().settings.lock().unwrap().jobs.clone()
}

/// `from`: the port at the other end of the connection the report came over
/// (endpoint.rs), to find the job's window by
pub fn report(app: &AppHandle, id: &str, name: &str, agent: bool, report: Report, from: Option<u16>) {
    let p = prefs(app);
    if !p.on {
        return;
    }
    let after = Duration::from_secs(p.after as u64);
    let lit = apply(&mut app.state::<Jobs>().list.lock().unwrap(), id, name, agent, report, after, Instant::now());
    if let Some(port) = from {
        find_home(app, id, port);
    }
    if lit {
        announce(app, id);
    } else if report != Report::Going {
        crate::alog!("afterglow: job {report:?}");
    }
    signals::emit_lanterns(app);
    crate::awake::nudge(app);
}

fn announce(app: &AppHandle, id: &str) {
    let found = app.state::<Jobs>().list.lock().unwrap().iter().find(|j| j.id == id).cloned();
    if let Some(j) = found {
        signals::announce(app, &format!("{PREFIX}{}", j.id), &label(&j), j.state.colour());
    }
}

fn label(j: &Job) -> String {
    match j.state {
        State::Running => format!("{}: running", j.name),
        State::Needs => format!("{}: needs you", j.name),
        State::Done => format!("{}: done", j.name),
        State::Failed => format!("{}: failed", j.name),
    }
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        loop {
            thread::sleep(Duration::from_secs(1));
            let (lit, dropped) = due(&mut app.state::<Jobs>().list.lock().unwrap(), Instant::now());
            for id in &lit {
                announce(&app, id);
            }
            if dropped || !lit.is_empty() {
                signals::emit_lanterns(&app);
                crate::awake::nudge(&app);
            }
            crate::petpop::tick(&app);
        }
    });
}

/// The lanterns of jobs (signals::lanterns adds them to the apps')
pub fn lanterns(app: &AppHandle) -> Vec<Lantern> {
    let list = app.state::<Jobs>().list.lock().unwrap().clone();
    list.iter().filter(|j| j.lit).map(|j| Lantern { source: format!("{PREFIX}{}", j.id), colour: j.state.colour(), kind: j.state.word() }).collect()
}

/// Every job, oldest first, for DeskPet (overlay/pet.rs): name, state,
/// seconds in this state, and seconds it ran before finishing
#[derive(Serialize)]
pub struct PetJob {
    /// which job, so the pet can say it was seen
    pub id: String,
    pub name: String,
    pub state: State,
    pub secs: u64,
    pub ran: u64,
}

pub fn snapshot(app: &AppHandle) -> Vec<PetJob> {
    if !prefs(app).on {
        return Vec::new();
    }
    let now = Instant::now();
    app.state::<Jobs>()
        .list
        .lock()
        .unwrap()
        .iter()
        .map(|j| PetJob {
            id: j.id.clone(),
            name: j.name.clone(),
            state: j.state,
            secs: now.duration_since(j.since).as_secs(),
            ran: if j.state == State::Running { 0 } else { j.since.duration_since(j.started).as_secs() },
        })
        .collect()
}

/// Edge's one drifting light while anything runs
pub fn running_light(app: &AppHandle) -> Option<Lantern> {
    running(app).map(|_| Lantern { source: format!("{PREFIX}:running"), colour: RUNNING, kind: "running" })
}

/// For the tray tooltip
pub fn name_of(app: &AppHandle, source: &str) -> Option<String> {
    let id = source.strip_prefix(PREFIX)?;
    app.state::<Jobs>().list.lock().unwrap().iter().find(|j| j.id == id).map(label)
}

/// The cursor rested on its lantern
pub fn seen(app: &AppHandle, source: &str) {
    let Some(id) = source.strip_prefix(PREFIX) else { return };
    see(&mut app.state::<Jobs>().list.lock().unwrap(), id);
}

fn see(list: &mut Vec<Job>, id: &str) {
    if let Some(i) = list.iter().position(|j| j.id == id) {
        if list[i].state == State::Needs {
            // still waiting, but you know
            list[i].lit = false;
            list[i].seen = true;
        } else if list[i].state != State::Running {
            list.remove(i);
        }
    }
}

fn running(app: &AppHandle) -> Option<String> {
    if !prefs(app).on {
        return None;
    }
    app.state::<Jobs>().list.lock().unwrap().iter().find(|j| j.state == State::Running).map(|j| j.name.clone())
}

/// Why the computer should stay awake (awake.rs)
pub fn awake_reason(app: &AppHandle) -> Option<String> {
    if !prefs(app).awake {
        return None;
    }
    running(app).map(|name| format!("{name} is working"))
}

// ---- the endpoint ----

#[derive(Deserialize)]
pub struct JobPost {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    pub state: String,
}

/// A name for people: short, no control characters
pub fn tidy_name(s: &str) -> String {
    let s: String = s.chars().filter(|c| !c.is_control()).take(40).collect();
    s.trim().to_string()
}

pub fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

pub fn handle(app: &AppHandle, post: JobPost, from: Option<u16>) -> Result<(), String> {
    if !valid_id(&post.id) {
        return Err("id: 1-64 letters, digits, - _ .".into());
    }
    let what = match post.state.as_str() {
        "start" => Report::Start,
        "needs" => Report::Needs,
        "done" => Report::Done,
        "failed" => Report::Failed,
        "end" => Report::End,
        _ => return Err("state: start, needs, done, failed or end".into()),
    };
    if !prefs(app).on {
        return Err("jobs are off (Settings → jobs)".into());
    }
    let mut name = tidy_name(post.name.as_deref().unwrap_or(""));
    if name.is_empty() {
        name = post.id.clone();
    }
    report(app, &post.id, &name, false, what, from);
    Ok(())
}

// ---- Settings → jobs ----

#[derive(Serialize)]
pub struct JobRow {
    id: String,
    name: String,
    state: State,
    /// Seconds in this state (running: since it started)
    secs: u64,
}

#[derive(Serialize)]
pub struct JobsState {
    jobs: Vec<JobRow>,
    claude: crate::claude::Status,
    /// The other coding agents (agents.rs)
    agents: Vec<crate::agents::Row>,
}

#[tauri::command]
pub fn jobs_state(app: AppHandle) -> JobsState {
    let now = Instant::now();
    let list = app.state::<Jobs>().list.lock().unwrap().clone();
    let jobs = list
        .iter()
        .rev()
        .map(|j| {
            let from = if j.state == State::Running { j.started } else { j.since };
            JobRow { id: j.id.clone(), name: j.name.clone(), state: j.state, secs: now.duration_since(from).as_secs() }
        })
        .collect();
    JobsState { jobs, claude: crate::claude::status(), agents: crate::agents::rows() }
}

#[tauri::command]
pub fn set_jobs(app: AppHandle, jobs: Prefs) {
    let jobs = jobs.tidy();
    if !jobs.on {
        app.state::<Jobs>().list.lock().unwrap().clear();
    }
    let snapshot = {
        let host = app.state::<Host>();
        let mut s = host.settings.lock().unwrap();
        s.jobs = jobs;
        s.clone()
    };
    settings::save(&app, &snapshot);
    signals::emit_lanterns(&app);
    crate::awake::nudge(&app);
}

#[tauri::command]
pub fn forget_job(app: AppHandle, id: String) {
    report(&app, &id, "", false, Report::End, None);
}

/// "try it": a sample that's over at once
#[tauri::command]
pub fn try_job(app: AppHandle, state: String) -> Result<(), String> {
    let post = |state: &str| JobPost { id: "try-it".into(), name: Some("try it".into()), state: state.into() };
    handle(&app, post("end"), None)?;
    handle(&app, post(&state), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AFTER30: Duration = Duration::from_secs(30);
    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }
    fn send(list: &mut Vec<Job>, agent: bool, r: Report, now: Instant) -> bool {
        apply(list, "a", "a", agent, r, AFTER30, now)
    }

    #[test]
    fn long_work_lights_up_and_short_work_ends_quietly() {
        let (mut l, t) = (Vec::new(), Instant::now());
        send(&mut l, false, Report::Start, t);
        assert!(!send(&mut l, false, Report::Done, t + s(29)));
        assert!(l.is_empty());
        send(&mut l, false, Report::Start, t);
        assert!(send(&mut l, false, Report::Failed, t + s(30)));
        assert_eq!((l[0].state, l[0].lit), (State::Failed, true));
    }

    #[test]
    fn a_job_first_heard_of_at_its_end_is_shown_unless_an_agent() {
        let (mut l, t) = (Vec::new(), Instant::now());
        assert!(!send(&mut l, true, Report::Done, t) && l.is_empty());
        assert!(send(&mut l, false, Report::Done, t));
    }

    #[test]
    fn needing_you_lights_after_a_moment_and_goes_out_when_answered() {
        let (mut l, t) = (Vec::new(), Instant::now());
        send(&mut l, true, Report::Start, t);
        send(&mut l, true, Report::Needs, t + s(5));
        // Claude Code says it twice (PermissionRequest, then Notification)
        send(&mut l, true, Report::Needs, t + s(6));
        assert!(due(&mut l, t + s(8)).0.is_empty());
        assert_eq!(due(&mut l, t + s(9)).0, vec!["a"]);
        send(&mut l, true, Report::Going, t + s(20));
        assert_eq!((l[0].state, l[0].lit), (State::Running, false));
    }

    #[test]
    fn a_late_report_does_not_restart_what_ended() {
        let (mut l, t) = (Vec::new(), Instant::now());
        send(&mut l, true, Report::Start, t);
        send(&mut l, true, Report::Done, t + s(60));
        send(&mut l, true, Report::Going, t + s(61));
        assert_eq!(l[0].state, State::Done);
        // the next prompt does
        send(&mut l, true, Report::Start, t + s(90));
        assert_eq!((l[0].state, l[0].lit), (State::Running, false));
    }

    #[test]
    fn an_unanswered_question_is_asked_again_three_times() {
        let (mut l, t) = (Vec::new(), Instant::now());
        send(&mut l, true, Report::Start, t);
        send(&mut l, true, Report::Needs, t + s(10));
        due(&mut l, t + s(15));
        // 45 s after it was asked, then every 90 s, three times in all
        assert!(ask_again(&mut l, t + s(54), 0).is_empty());
        assert_eq!(ask_again(&mut l, t + s(55), 0), vec![("a".to_string(), "a".to_string())]);
        assert!(ask_again(&mut l, t + s(144), 0).is_empty());
        assert_eq!(ask_again(&mut l, t + s(145), 0).len(), 1);
        assert_eq!(ask_again(&mut l, t + s(235), 0).len(), 1);
        assert!(ask_again(&mut l, t + s(2000), 0).is_empty());
        // answered and asked anew: it starts over
        send(&mut l, true, Report::Going, t + s(2001));
        send(&mut l, true, Report::Needs, t + s(2002));
        due(&mut l, t + s(2010));
        assert_eq!(ask_again(&mut l, t + s(2050), 0).len(), 1);
    }

    #[test]
    fn a_question_you_know_of_is_not_asked_again() {
        let (mut l, t) = (Vec::new(), Instant::now());
        send(&mut l, true, Report::Start, t);
        send(&mut l, true, Report::Needs, t);
        due(&mut l, t + s(5));
        // its own window is in front: you're looking at it
        l[0].home = Some((77, 1));
        assert!(ask_again(&mut l, t + s(60), 77).is_empty());
        // you switched away: now it's due, and nothing was used up meanwhile
        assert_eq!(ask_again(&mut l, t + s(61), 12).len(), 1);
        assert_eq!(l[0].asked, 1);
        // its lantern was seen
        see(&mut l, "a");
        assert!(ask_again(&mut l, t + s(600), 0).is_empty());
        // one that held the pet back from the start: a job that waited while
        // nothing was due is shown along, and counted
        apply(&mut l, "b", "b", true, Report::Start, AFTER30, t + s(700));
        apply(&mut l, "c", "c", true, Report::Start, AFTER30, t + s(700));
        apply(&mut l, "b", "b", true, Report::Needs, AFTER30, t + s(700));
        apply(&mut l, "c", "c", true, Report::Needs, AFTER30, t + s(730));
        due(&mut l, t + s(740));
        assert_eq!(ask_again(&mut l, t + s(745), 0).len(), 2);
        assert!(ask_again(&mut l, t + s(776), 0).is_empty());
    }

    #[test]
    fn the_folder_is_the_hint_for_an_agents_window() {
        assert_eq!(hint("Claude afterglow", true), "afterglow");
        assert_eq!(hint("Codex my site", true), "my site");
        assert_eq!(hint("Claude", true), "");
        assert_eq!(hint("cargo build", false), "cargo build");
    }

    #[test]
    fn seen_goes_dark_and_stays_dark() {
        let (mut l, t) = (Vec::new(), Instant::now());
        send(&mut l, true, Report::Start, t);
        send(&mut l, true, Report::Needs, t + s(1));
        due(&mut l, t + s(6));
        see(&mut l, "a");
        assert!(!l[0].lit && due(&mut l, t + s(20)).0.is_empty());
        send(&mut l, true, Report::Done, t + s(60));
        see(&mut l, "a");
        assert!(l.is_empty());
    }

    #[test]
    fn a_silent_agent_is_forgotten_but_a_long_build_is_not() {
        let (mut l, t) = (Vec::new(), Instant::now());
        apply(&mut l, "a", "a", true, Report::Start, AFTER30, t);
        apply(&mut l, "b", "b", false, Report::Start, AFTER30, t);
        assert!(due(&mut l, t + AGENT_SILENT).1);
        assert_eq!(l.len(), 1);
        assert!(due(&mut l, t + FORGET).1 && l.is_empty());
    }

    #[test]
    fn off_in_older_settings() {
        let s: settings::Settings = serde_json::from_str("{}").unwrap();
        assert!(!s.jobs.on);
    }
}
