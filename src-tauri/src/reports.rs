// Problem reports: kept on this computer, sent only by hand.
//
// When AfterGlow hits a problem it writes a short report to reports.json in
// the settings folder (beside afterglow.log). Nothing is sent. While one
// waits, a line at the top of the tray menu says so and opens Settings →
// general → problem reports, which shows each report word for word with
// "send" and "discard". Send posts them to the counter (counter/ in this
// repository, POST /report) and removes them here; "never ask" (the `reports`
// setting) keeps the tray quiet.
//
// A report holds exactly the fields of `Report`, and no more: the version,
// the system, where in the code, the thread, the message, the wallpaper
// showing, what draws it, and how many monitors. Nothing about apps, messages
// or files; the home folder in a message is written as "~". All of it is
// listed in docs/what-afterglow-sends.md.
//
// Three kinds:
//   fatal      a panic that ended AfterGlow (logfile.rs catches every panic)
//   recovered  a wallpaper's panic, after which it was drawn again
//   error      a named failure the app carried on from (`error` below)
//
// At most ten are kept. The same problem again is counted (`times`), not kept
// twice. A panic is written from the panic hook, just before the process
// ends, so everything here that a panic reaches avoids waiting on a lock.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, TryLockError};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::host::Host;
use crate::settings;

pub const MENU_ID: &str = "reports";
/// The most reports kept; a new one then takes the oldest one's place
const MOST: usize = 10;
const ADDRESS: &str = "https://afterglow-updates.heywajih.com/report";
/// The longest each text may be: the counter refuses anything longer
/// (counter/src/counter.ts `TEXTS`)
const PLACE: usize = 120;
const THREAD: usize = 60;
const MESSAGE: usize = 300;
const WALLPAPER: usize = 40;
const GPU: usize = 80;
const OS_VERSION: usize = 40;

/// One report, exactly as it is kept, shown and sent
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Report {
    pub version: String,
    /// "windows" or "macos"
    pub os: String,
    pub os_version: String,
    /// "fatal", "recovered" or "error"
    pub kind: String,
    /// Where in the code: "src-tauri/src/host.rs:388", or an error's own name
    pub place: String,
    pub thread: String,
    pub message: String,
    /// The wallpaper showing (its id), "" when none was
    pub wallpaper: String,
    /// "gpu", "cpu" or "" (nothing was drawing)
    pub renderer: String,
    /// The graphics card's name
    pub gpu: String,
    pub monitors: u32,
    /// How often this happened before the report was sent
    pub times: u32,
}

/// What a report says about the moment: kept current by nativewall.rs
struct Context {
    wallpaper: String,
    renderer: &'static str,
    gpu: String,
    monitors: u32,
}

static CONTEXT: Mutex<Context> = Mutex::new(Context { wallpaper: String::new(), renderer: "", gpu: String::new(), monitors: 0 });
/// reports.json, the system's version and the home folder: found once, at start
static FILE: OnceLock<PathBuf> = OnceLock::new();
static SYSTEM: OnceLock<String> = OnceLock::new();
static HOME: OnceLock<String> = OnceLock::new();
/// One writer at a time
static WRITING: Mutex<()> = Mutex::new(());
/// For the tray line, once the app runs
static APP: OnceLock<AppHandle> = OnceLock::new();

/// Called with the log (logfile.rs init and join): where reports are kept
pub fn open(folder: Option<PathBuf>) {
    if let Some(dir) = folder {
        let _ = FILE.set(dir.join("reports.json"));
    }
    let _ = SYSTEM.set(tidy(&system_version(), "", OS_VERSION));
    let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
    let _ = HOME.set(home);
}

/// The wallpaper showing and on how many monitors (nativewall.rs)
pub fn showing(wallpaper: &str, monitors: Option<usize>) {
    let mut c = CONTEXT.lock().unwrap_or_else(|p| p.into_inner());
    c.wallpaper = wallpaper.to_string();
    if let Some(n) = monitors {
        c.monitors = n.min(16) as u32;
    }
}

/// What draws the walls, as native/src/wall.rs names it once they draw: the
/// graphics card's name, or "CPU: why"
pub fn drawing(card: &str) {
    let mut c = CONTEXT.lock().unwrap_or_else(|p| p.into_inner());
    if card.starts_with("CPU") {
        c.renderer = "cpu";
        c.gpu = String::new();
    } else {
        c.renderer = "gpu";
        c.gpu = card.to_string();
    }
}

/// A panic, from the panic hook (logfile.rs). `file` and `line`: where.
pub fn panicked(thread: &str, file: &str, line: u32, message: &str) {
    // a wallpaper's panic is caught and the wallpaper drawn again; any other ends the app
    let kind = if thread == "afterglow walls" { "recovered" } else { "fatal" };
    note(kind, &place_of(file, line), thread, message);
}

/// A failure the app carried on from. `place` is a name that stays the same
/// from version to version ("src-tauri/src/updates.rs install"), so reports
/// of one problem are counted together.
pub fn error(place: &str, message: &str) {
    let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
    note("error", place, &thread, message);
}

fn note(kind: &str, place: &str, thread: &str, message: &str) {
    let Some(path) = FILE.get() else { return };
    // never wait here: a panic may have come while the context was being set
    let (wallpaper, renderer, gpu, monitors) = match CONTEXT.try_lock() {
        Ok(c) => (c.wallpaper.clone(), c.renderer, c.gpu.clone(), c.monitors),
        Err(TryLockError::Poisoned(p)) => {
            let c = p.into_inner();
            (c.wallpaper.clone(), c.renderer, c.gpu.clone(), c.monitors)
        }
        Err(TryLockError::WouldBlock) => (String::new(), "", String::new(), 0),
    };
    let home = HOME.get().map(String::as_str).unwrap_or("");
    let report = Report {
        version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        os_version: SYSTEM.get().cloned().unwrap_or_default(),
        kind: kind.to_string(),
        place: tidy(place, home, PLACE),
        thread: tidy(thread, home, THREAD),
        message: tidy(message, home, MESSAGE),
        wallpaper: tidy(&wallpaper, home, WALLPAPER),
        renderer: renderer.to_string(),
        gpu: tidy(&gpu, home, GPU),
        monitors,
        times: 1,
    };
    {
        let _one = WRITING.lock().unwrap_or_else(|p| p.into_inner());
        let mut all = read(path);
        add(&mut all, report);
        write(path, &all);
    }
    // a fatal one is read at the next start; the others get their line now
    if kind != "fatal" {
        show_line();
    }
}

/// Put `report` with the others: the same problem in the same version is
/// counted, and the eleventh takes the oldest one's place
fn add(all: &mut Vec<Report>, report: Report) {
    if let Some(same) = all.iter_mut().find(|r| r.version == report.version && r.kind == report.kind && r.place == report.place) {
        same.times = (same.times + 1).min(9999);
        return;
    }
    while all.len() >= MOST {
        all.remove(0);
    }
    all.push(report);
}

/// Text made safe to keep and send: one line, the home folder as "~", at most
/// `most` long (counted as the counter counts, in UTF-16 units)
fn tidy(text: &str, home: &str, most: usize) -> String {
    let mut s = text.to_string();
    if home.len() > 3 {
        // as it is, and as Rust and some libraries write Windows paths
        for form in [home.to_string(), home.replace('\\', "/"), home.replace('\\', "\\\\")] {
            s = without(&s, &form);
        }
    }
    let mut out = String::new();
    let mut units = 0;
    let mut space = false;
    for c in s.chars() {
        // line breaks and other control characters become one space
        let c = if c.is_control() { ' ' } else { c };
        if c == ' ' && space {
            continue;
        }
        space = c == ' ';
        units += c.len_utf16();
        if units > most {
            break;
        }
        out.push(c);
    }
    out.trim().to_string()
}

/// `text` with every `from` in it, in capitals or not, written as "~"
fn without(text: &str, from: &str) -> String {
    // (ASCII lower case keeps every letter where it was)
    let (low, find) = (text.to_ascii_lowercase(), from.to_ascii_lowercase());
    let mut out = String::new();
    let mut at = 0;
    while let Some(i) = low[at..].find(&find) {
        out.push_str(&text[at..at + i]);
        out.push('~');
        at += i + find.len();
    }
    out.push_str(&text[at..]);
    out
}

/// "src-tauri/src/host.rs:388" from the path the compiler recorded: the same
/// on every computer that builds AfterGlow, and never a folder of its user
fn place_of(file: &str, line: u32) -> String {
    let file = file.replace('\\', "/");
    let short = if let Some(at) = file.rfind("/src-tauri/") {
        file[at + 1..].to_string()
    } else if let Some(at) = file.rfind("/native/src/") {
        file[at + 1..].to_string()
    } else if let Some(at) = file.find("/registry/src/") {
        // a library: its own name and file ("wgpu-core-30.0.0/src/device.rs")
        file[at + "/registry/src/".len()..].split_once('/').map(|(_, rest)| rest.to_string()).unwrap_or_default()
    } else if let Some(at) = file.find("/library/") {
        // Rust's own library
        file[at + 1..].to_string()
    } else if file.starts_with("src/") {
        format!("src-tauri/{file}")
    } else if file.starts_with('/') || file.contains(':') {
        // some other full path: only the file's name
        file.rsplit('/').next().unwrap_or_default().to_string()
    } else {
        file
    };
    let short = if short.is_empty() { "unknown".to_string() } else { short };
    tidy(&format!("{short}:{line}"), "", PLACE)
}

fn read(path: &Path) -> Vec<Report> {
    let Ok(text) = fs::read_to_string(path) else { return Vec::new() };
    let mut all: Vec<Report> = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
    all.truncate(MOST);
    all
}

fn write(path: &Path, all: &[Report]) {
    if all.is_empty() {
        let _ = fs::remove_file(path);
        return;
    }
    let Ok(text) = serde_json::to_string_pretty(all) else { return };
    // whole or not at all: written beside it, then moved over it
    let new = path.with_extension("json.new");
    if fs::write(&new, text).is_ok() {
        let _ = fs::rename(&new, path);
    }
}

/// The reports that wait
fn waiting() -> Vec<Report> {
    FILE.get().map(|path| read(path)).unwrap_or_default()
}

/// "11 (26100)" on Windows, "26.6" on a Mac
fn system_version() -> String {
    #[cfg(windows)]
    {
        use windows::core::w;
        use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
        let mut buf = [0u16; 32];
        let mut size = (buf.len() * 2) as u32;
        let read = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"), w!("CurrentBuildNumber"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut std::ffi::c_void), Some(&mut size)) };
        if read.is_err() {
            return String::new();
        }
        let build = String::from_utf16_lossy(&buf).trim_end_matches('\0').to_string();
        // Windows 11 began at build 22000
        let name = if build.parse::<u32>().is_ok_and(|b| b >= 22000) { "11" } else { "10" };
        format!("{name} ({build})")
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("sw_vers").arg("-productVersion").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        String::new()
    }
}

// ---- the tray line -----------------------------------------------------------

/// Once the app runs (after tray::build): the line for reports that waited
/// through a restart, such as one written as AfterGlow crashed
pub fn start(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let n = waiting().len();
    if n > 0 {
        crate::alog!("afterglow: reports: {n} waiting (Settings → general; nothing is sent unless you send it)");
    }
    show_line();
    try_one(app);
}

fn line_text(n: usize) -> String {
    if n == 1 { "A problem report is waiting: open to read it".to_string() } else { format!("{n} problem reports are waiting: open to read them") }
}

/// The line as it should be now: there while a report waits and "ask me" is chosen
fn show_line() {
    let Some(app) = APP.get() else { return };
    let a = app.clone();
    // on the main thread, so no lock is waited for where the problem happened
    let _ = app.run_on_main_thread(move || {
        let ask = a.state::<Host>().settings.lock().unwrap().reports != "never";
        let n = waiting().len();
        crate::tray::top_line(&a, MENU_ID, (ask && n > 0).then(|| line_text(n)));
    });
}

// ---- Settings → general → problem reports ------------------------------------

#[derive(Serialize)]
pub struct State {
    /// "ask" or "never"
    ask: String,
    reports: Vec<Report>,
    /// Where send posts them
    to: String,
}

fn address() -> String {
    std::env::var("AFTERGLOW_REPORT_URL").ok().filter(|u| u.starts_with("http")).unwrap_or_else(|| ADDRESS.to_string())
}

/// "afterglow-updates.heywajih.com" from the address
fn host_of(address: &str) -> String {
    address.split("://").nth(1).unwrap_or(address).split('/').next().unwrap_or_default().to_string()
}

#[tauri::command]
pub fn reports_state(app: AppHandle) -> State {
    let ask = app.state::<Host>().settings.lock().unwrap().reports.clone();
    State { ask: if ask == "never" { ask } else { "ask".into() }, reports: waiting(), to: host_of(&address()) }
}

/// Send every report that waits, each on its own, and remove here what
/// arrived. Ok: how many were sent. Err: why the rest are still here.
#[tauri::command(async)]
pub fn send_reports() -> Result<usize, String> {
    let Some(path) = FILE.get() else { return Err("no settings folder".into()) };
    let address = address();
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(8)).timeout(Duration::from_secs(15)).build();
    let mut gone: Vec<Report> = Vec::new();
    let mut sent = 0;
    let mut failed = None;
    for report in waiting() {
        match agent.post(&address).send_json(&report) {
            Ok(_) => {
                sent += 1;
                gone.push(report);
            }
            // one the counter will never take: keeping it would fail every time
            Err(ureq::Error::Status(code, _)) if code == 400 || code == 413 => {
                crate::alog!("afterglow: reports: one was refused ({code}) and removed");
                gone.push(report);
            }
            Err(ureq::Error::Status(429, _)) => {
                failed = Some("enough reports for today: the rest are kept for later".to_string());
                break;
            }
            Err(ureq::Error::Status(code, _)) => {
                failed = Some(format!("{} answered {code}", host_of(&address)));
                break;
            }
            Err(ureq::Error::Transport(t)) => {
                crate::alog!("afterglow: reports: not sent: {:?}", t.kind());
                failed = Some(format!("no answer from {}", host_of(&address)));
                break;
            }
        }
    }
    {
        let _one = WRITING.lock().unwrap_or_else(|p| p.into_inner());
        // read again: a new one may have been written meanwhile, and stays
        let left: Vec<Report> = read(path).into_iter().filter(|r| !gone.contains(r)).collect();
        write(path, &left);
    }
    if sent > 0 {
        crate::alog!("afterglow: reports: {sent} sent by hand to {}", host_of(&address));
    }
    show_line();
    match failed {
        Some(why) => Err(why),
        None => Ok(sent),
    }
}

/// Remove every report that waits, sending nothing. How many there were.
#[tauri::command]
pub fn discard_reports() -> usize {
    let Some(path) = FILE.get() else { return 0 };
    let n = {
        let _one = WRITING.lock().unwrap_or_else(|p| p.into_inner());
        let n = read(path).len();
        write(path, &[]);
        n
    };
    crate::alog!("afterglow: reports: {n} discarded, nothing sent");
    show_line();
    n
}

/// "ask" (the tray says when a report waits) or "never" (it stays quiet;
/// reports are still kept here, and still only sent by hand)
#[tauri::command]
pub fn set_reports(app: AppHandle, ask: String) -> Result<(), String> {
    if ask != "ask" && ask != "never" {
        return Err(format!("unknown choice {ask}"));
    }
    let host = app.state::<Host>();
    let snapshot = {
        let mut s = host.settings.lock().unwrap();
        s.reports = ask;
        s.clone()
    };
    settings::save(&app, &snapshot);
    show_line();
    Ok(())
}

// ---- trying it ---------------------------------------------------------------

/// AFTERGLOW_TEST_PROBLEM=fatal|error, in a development build or a test copy
/// (one built with its own identifier) only: 5 s after starting, a panic on
/// the main thread, or a sample error. A wallpaper's panic has its own switch
/// (AFTERGLOW_FAIL=panic, native/src/wall.rs).
fn try_one(app: &AppHandle) {
    let test_copy = cfg!(debug_assertions) || app.config().identifier != "com.wajenaqv.afterglow";
    let Some(what) = std::env::var("AFTERGLOW_TEST_PROBLEM").ok().filter(|_| test_copy) else { return };
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(5));
        match what.as_str() {
            "fatal" => {
                let _ = app.run_on_main_thread(|| panic!("a test panic on the main thread (AFTERGLOW_TEST_PROBLEM=fatal)"));
            }
            "error" => error("src-tauri/src/reports.rs try_one", &format!("a test error; a path: {}", std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default())),
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(kind: &str, place: &str) -> Report {
        Report { version: "0.3.5".into(), os: "windows".into(), os_version: "11 (26100)".into(), kind: kind.into(), place: place.into(), thread: "main".into(), message: "m".into(), wallpaper: "shimmer".into(), renderer: "gpu".into(), gpu: "card".into(), monitors: 2, times: 1 }
    }

    #[test]
    fn the_same_problem_is_counted_not_kept_twice() {
        let mut all = Vec::new();
        add(&mut all, report("recovered", "native/src/scenes/sakura.rs:233"));
        add(&mut all, report("recovered", "native/src/scenes/sakura.rs:233"));
        add(&mut all, report("fatal", "native/src/scenes/sakura.rs:233"));
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].times, 2);
        assert_eq!(all[1].times, 1);
        // another version's is its own report
        let mut later = report("recovered", "native/src/scenes/sakura.rs:233");
        later.version = "0.3.6".into();
        add(&mut all, later);
        assert_eq!(all.len(), 3);
    }

    #[test]
    fn at_most_ten_are_kept_and_the_oldest_makes_room() {
        let mut all = Vec::new();
        for i in 0..12 {
            add(&mut all, report("error", &format!("place {i}")));
        }
        assert_eq!(all.len(), MOST);
        assert_eq!(all[0].place, "place 2");
        assert_eq!(all[9].place, "place 11");
        let mut many = report("error", "often");
        many.times = 9999;
        let mut all = vec![many];
        add(&mut all, report("error", "often"));
        assert_eq!(all[0].times, 9999);
    }

    #[test]
    fn the_home_folder_is_written_as_a_tilde() {
        let home = r"C:\Users\somebody";
        assert_eq!(tidy(r"could not read C:\Users\somebody\AppData\x.json", home, 300), r"could not read ~\AppData\x.json");
        assert_eq!(tidy("could not read C:/Users/somebody/x.json", home, 300), "could not read ~/x.json");
        assert_eq!(tidy(r#"path: "C:\\Users\\somebody\\x""#, home, 300), r#"path: "~\\x""#);
        assert_eq!(tidy("/Users/somebody/Library/x", "/Users/somebody", 300), "~/Library/x");
        // Windows doesn't mind capitals in a path, and neither does this
        assert_eq!(tidy(r"c:\users\SOMEBODY\x and C:\Users\somebody\y", home, 300), r"~\x and ~\y");
        // no home known: nothing is replaced (and "" would match everywhere)
        assert_eq!(tidy("plain", "", 300), "plain");
    }

    #[test]
    fn text_is_one_line_and_never_too_long_for_the_counter() {
        assert_eq!(tidy("one\r\n  two\tthree\u{7f}", "", 300), "one two three");
        assert_eq!(tidy(&"x".repeat(500), "", 300).len(), 300);
        // counted in UTF-16 units, as the counter counts: 😀 is two
        let cut = tidy(&"😀".repeat(200), "", 300);
        assert_eq!(cut.encode_utf16().count(), 300);
        assert_eq!(tidy("é", "", 0), "");
    }

    #[test]
    fn a_place_is_the_same_wherever_afterglow_was_built() {
        assert_eq!(place_of("src/host.rs", 388), "src-tauri/src/host.rs:388");
        assert_eq!(place_of(r"src\platform\windows.rs", 7), "src-tauri/src/platform/windows.rs:7");
        assert_eq!(place_of(r"D:\a\afterglow\afterglow\native\src\scenes\sakura.rs", 233), "native/src/scenes/sakura.rs:233");
        assert_eq!(place_of("/Users/runner/work/afterglow/afterglow/src-tauri/src/tray.rs", 9), "src-tauri/src/tray.rs:9");
        assert_eq!(place_of(r"C:\Users\somebody\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\wgpu-core-30.0.0\src\device\resource.rs", 12), "wgpu-core-30.0.0/src/device/resource.rs:12");
        assert_eq!(place_of("/rustc/abc123/library/core/src/option.rs", 2), "library/core/src/option.rs:2");
        assert_eq!(place_of(r"C:\Users\somebody\elsewhere\thing.rs", 3), "thing.rs:3");
        assert_eq!(place_of("", 0), "unknown:0");
        assert!(place_of(&format!("native/src/{}.rs", "a".repeat(300)), 1).len() <= PLACE);
    }

    #[test]
    fn a_report_is_written_as_the_counter_reads_it() {
        // the names and their order: counter/src/counter.ts `readReport`
        let text = serde_json::to_string(&report("fatal", "src-tauri/src/host.rs:388")).unwrap();
        assert_eq!(text, r#"{"version":"0.3.5","os":"windows","os_version":"11 (26100)","kind":"fatal","place":"src-tauri/src/host.rs:388","thread":"main","message":"m","wallpaper":"shimmer","renderer":"gpu","gpu":"card","monitors":2,"times":1}"#);
    }

    #[test]
    fn reports_are_kept_in_a_file_and_gone_when_none_are_left() {
        let dir = std::env::temp_dir().join(format!("afterglow-reports-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("reports.json");
        assert!(read(&path).is_empty());
        write(&path, &[report("error", "a"), report("fatal", "b")]);
        let back = read(&path);
        assert_eq!(back.len(), 2);
        assert_eq!(back[1], report("fatal", "b"));
        // a file something else wrote badly is no reports, not a crash
        fs::write(&path, "not json").unwrap();
        assert!(read(&path).is_empty());
        write(&path, &[]);
        assert!(!path.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_tray_line_counts() {
        assert_eq!(line_text(1), "A problem report is waiting: open to read it");
        assert_eq!(line_text(4), "4 problem reports are waiting: open to read them");
        assert_eq!(host_of(ADDRESS), "afterglow-updates.heywajih.com");
        assert_eq!(host_of("http://localhost:8787/report"), "localhost:8787");
    }
}
