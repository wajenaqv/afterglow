// What you can type in the tools panel: "focus 25", "timer 4 tea", "sound
// desk". `read` turns a line into a `Cmd`, `suggest` completes one while you
// type, `run` does it and says what happened. The local endpoint takes the
// same lines ("tool" in commands.rs).

use tauri::AppHandle;

use super::{colour, find, focus, icons, monitors, screentests, sound};

#[derive(Debug, PartialEq)]
pub enum Cmd {
    Focus(Option<u64>),
    Timer(u64, String),
    StopFocus,
    StopTimer,
    Stop,
    Dim(i32),
    Mode(String),
    Sound(String),
    /// minutes; 0: until off
    Awake(u32),
    Sleep,
    Icons,
    Find,
    Test(String),
    Pick,
    Use(String),
}

/// Which tool a line needs ("" = none: timer and colour are always there)
fn tool_of(cmd: &Cmd) -> &'static str {
    match cmd {
        Cmd::Focus(_) | Cmd::StopFocus => "focus",
        Cmd::Dim(_) | Cmd::Mode(_) => "monitors",
        Cmd::Sound(_) => "sound",
        Cmd::Awake(_) | Cmd::Sleep => "awake",
        Cmd::Icons => "icons",
        Cmd::Find => "find",
        Cmd::Test(_) => "tests",
        Cmd::Timer(..) | Cmd::StopTimer | Cmd::Stop | Cmd::Pick | Cmd::Use(_) => "",
    }
}

/// The name people know a tool by
pub fn name_of(id: &str) -> &str {
    match id {
        "find" => "find cursor",
        "tests" => "screen tests",
        other => other,
    }
}

/// `modes`: the monitors' modes, each a command by its own name
pub fn read(line: &str, modes: &[String]) -> Option<Cmd> {
    let line = line.trim().to_lowercase();
    let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((&line, ""));
    let rest = rest.trim();
    // "25", "25m", "1 hour", "1h", "90 min"
    let minutes = |s: &str| -> Option<u64> {
        let digits: String = s.chars().take_while(char::is_ascii_digit).collect();
        let n: u64 = digits.parse().ok()?;
        let unit = s[digits.len()..].trim_start();
        Some(if unit.starts_with('h') { n.saturating_mul(60) } else { n }).filter(|m| (1..=focus::MOST).contains(m))
    };
    Some(match word {
        "focus" if rest.is_empty() => Cmd::Focus(None),
        "focus" if rest == "stop" => Cmd::StopFocus,
        "focus" => Cmd::Focus(Some(minutes(rest)?)),
        "timer" if rest == "stop" => Cmd::StopTimer,
        "timer" => {
            let (n, name) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            // (the unit may stand apart: "1 hour bread")
            let (n, name) = match name.split_once(char::is_whitespace).unwrap_or((name, "")) {
                ("h" | "hour" | "hours", name) => (format!("{n}h"), name),
                ("m" | "min" | "minutes", name) => (n.to_string(), name),
                _ => (n.to_string(), name),
            };
            Cmd::Timer(minutes(&n)?, name.trim().to_string())
        }
        "stop" => match rest {
            "" => Cmd::Stop,
            "focus" => Cmd::StopFocus,
            "timer" => Cmd::StopTimer,
            _ => return None,
        },
        "dim" | "brightness" => Cmd::Dim(rest.trim_end_matches('%').parse::<i32>().ok()?.clamp(0, 100)),
        "sound" if !rest.is_empty() => Cmd::Sound(rest.into()),
        "awake" => match rest {
            "" | "until off" => Cmd::Awake(0),
            "off" => Cmd::Sleep,
            r => Cmd::Awake(minutes(r)? as u32),
        },
        "icons" => Cmd::Icons,
        "find" => Cmd::Find,
        "test" => Cmd::Test(if rest.is_empty() { "pixels".into() } else { rest.into() }),
        "pick" => Cmd::Pick,
        "use" if !rest.is_empty() => Cmd::Use(rest.into()),
        w if rest.is_empty() && modes.iter().any(|m| m.to_lowercase() == w) => Cmd::Mode(w.into()),
        _ => return None,
    })
}

/// Everything there is to complete: (line, what it does, its tool)
fn all(app: &AppHandle) -> Vec<(String, String, &'static str)> {
    let p = super::prefs(app);
    let mut all: Vec<(String, String, &'static str)> = Vec::new();
    let mut add = |line: String, says: &str, tool: &'static str| all.push((line, says.to_string(), tool));
    for n in [p.focus.minutes, 25, 45, 60] {
        add(format!("focus {n}"), "a round, then a break", "focus");
    }
    for n in [3, 5, 10, 30] {
        add(format!("timer {n}"), "minutes, and a name if you like: timer 4 tea", "");
    }
    add("stop".into(), "the focus round and the timer", "");
    add("dim 40".into(), "every monitor to 40%", "monitors");
    for m in &p.monitors.modes {
        add(m.name.to_lowercase(), "monitors", "monitors");
    }
    for n in sound::names(app) {
        add(format!("sound {n}"), "play here from now on", "sound");
    }
    add("awake 1 hour".into(), "no sleep for an hour", "awake");
    add("awake".into(), "no sleep until you turn it off", "awake");
    add("awake off".into(), "sleep as usual", "awake");
    add("icons".into(), "show or hide the desktop's icons", "icons");
    add("find".into(), "find the cursor", "find");
    for (id, name) in screentests::names() {
        add(format!("test {id}"), name, "tests");
    }
    add("pick".into(), "a colour from the screen", "");
    let mut had = Vec::new();
    all.retain(|a| !had.contains(&a.0) && { had.push(a.0.clone()); true });
    all
}

/// Completions for what's typed so far: those that begin with it, then those
/// that hold it. A switched-off tool's say so.
pub fn suggest(app: &AppHandle, typed: &str) -> Vec<(String, String)> {
    let p = super::prefs(app);
    let modes: Vec<String> = p.monitors.modes.iter().map(|m| m.name.clone()).collect();
    pick(all(app), typed, &modes, |tool| super::why_not(tool).is_none())
        .into_iter()
        .map(|(line, says, tool)| {
            let off = !tool.is_empty() && !p.is_on(tool);
            (line, if off { format!("{}: that tool is off", name_of(tool)) } else { says })
        })
        .collect()
}

fn pick(all: Vec<(String, String, &'static str)>, typed: &str, modes: &[String], there: impl Fn(&str) -> bool) -> Vec<(String, String, &'static str)> {
    let typed = typed.trim_start().to_lowercase();
    if typed.is_empty() {
        return Vec::new();
    }
    let (first, rest): (Vec<_>, Vec<_>) = all.into_iter().filter(|a| a.0.contains(typed.trim_end()) && there(a.2)).partition(|a| a.0.starts_with(typed.trim_end()));
    let mut list: Vec<_> = first.into_iter().chain(rest).take(5).collect();
    // what's typed already works as it is ("timer 4 tea"): that goes first
    if let Some(cmd) = read(&typed, modes) {
        let line = typed.trim_end().to_string();
        let says = list.iter().find(|l| l.0 == line).map_or(String::new(), |l| l.1.clone());
        list.retain(|l| l.0 != line);
        list.insert(0, (line, says, tool_of(&cmd)));
        list.truncate(5);
    }
    list
}

/// A line as something to do, when its tool is there and on
pub fn ready(app: &AppHandle, line: &str) -> Result<Cmd, String> {
    let modes: Vec<String> = super::prefs(app).monitors.modes.iter().map(|m| m.name.clone()).collect();
    let cmd = read(line, &modes).ok_or("nothing by that name")?;
    let tool = tool_of(&cmd);
    if !tool.is_empty() {
        if let Some(why) = super::why_not(tool) {
            return Err(format!("{}: {why}", name_of(tool)));
        }
        if !super::is_on(app, tool) {
            return Err(format!("{}: that tool is off", name_of(tool)));
        }
    }
    Ok(cmd)
}

/// Do it, and say what happened. Err: why not.
pub fn run(app: &AppHandle, line: &str) -> Result<String, String> {
    Ok(match ready(app, line)? {
        Cmd::Focus(n) => format!("focus: {} min", focus::begin(app, n)),
        Cmd::Timer(n, name) => {
            focus::start_timer(app, n, &name);
            if name.is_empty() { format!("timer: {n} min") } else { format!("timer: {n} min, {name}") }
        }
        Cmd::StopFocus => {
            focus::stop(app);
            "stopped".into()
        }
        Cmd::StopTimer => {
            focus::stop_timer(app);
            "stopped".into()
        }
        Cmd::Stop => {
            focus::stop(app);
            focus::stop_timer(app);
            "stopped".into()
        }
        Cmd::Dim(n) => {
            monitors::all_to(app, n);
            format!("monitors at {n}%")
        }
        Cmd::Mode(m) => {
            monitors::set_mode(app, &m)?;
            format!("monitors: {m}")
        }
        Cmd::Sound(name) => format!("playing on {}", sound::choose_by_name(app, &name)?),
        Cmd::Awake(0) => {
            crate::awake::choose(app, "on")?;
            "awake until you turn it off".into()
        }
        Cmd::Awake(n) => {
            crate::awake::for_minutes(app, n as u64);
            if n % 60 == 0 { format!("awake: {} hour{}", n / 60, if n == 60 { "" } else { "s" }) } else { format!("awake: {n} min") }
        }
        Cmd::Sleep => {
            crate::awake::choose(app, "off")?;
            "sleep is allowed".into()
        }
        Cmd::Icons => (if icons::toggle(app) { "icons showing" } else { "icons hidden" }).into(),
        Cmd::Find => {
            find::here(app);
            String::new()
        }
        Cmd::Test(name) => {
            screentests::begin(app, &name)?;
            String::new()
        }
        Cmd::Pick => {
            colour::begin(app)?;
            String::new()
        }
        Cmd::Use(what) => colour::use_for(app, &what)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(line: &str) -> Option<Cmd> {
        read(line, &["day".into(), "Night".into()])
    }

    #[test]
    fn lines_mean_what_they_say() {
        assert_eq!(cmd("focus 25"), Some(Cmd::Focus(Some(25))));
        assert_eq!(cmd("  Focus "), Some(Cmd::Focus(None)));
        assert_eq!(cmd("timer 4 green tea"), Some(Cmd::Timer(4, "green tea".into())));
        assert_eq!(cmd("timer 1 hour bread"), Some(Cmd::Timer(60, "bread".into())));
        assert_eq!(cmd("timer 90m"), Some(Cmd::Timer(90, String::new())));
        assert_eq!(cmd("dim 40%"), Some(Cmd::Dim(40)));
        assert_eq!(cmd("awake 1 hour"), Some(Cmd::Awake(60)));
        assert_eq!(cmd("awake 2h"), Some(Cmd::Awake(120)));
        assert_eq!(cmd("awake off"), Some(Cmd::Sleep));
        assert_eq!(cmd("stop timer"), Some(Cmd::StopTimer));
        assert_eq!(cmd("night"), Some(Cmd::Mode("night".into())));
        assert_eq!(cmd("sound desk speakers"), Some(Cmd::Sound("desk speakers".into())));
    }

    #[test]
    fn nonsense_does_nothing() {
        for line in ["", "focus soon", "timer", "timer 0", "timer tea", "dim", "sound", "stop it", "format c:", "timer 99999999999999999999", "focus 25é"] {
            assert!(!matches!(cmd(line), Some(c) if c != Cmd::Focus(Some(25))), "{line}");
        }
    }

    #[test]
    fn what_is_typed_and_works_comes_first() {
        let list = || vec![("timer 3".to_string(), String::new(), ""), ("test pixels".to_string(), String::new(), "tests"), ("stop".to_string(), String::new(), "")];
        let lines = |typed: &str| pick(list(), typed, &[], |_| true).into_iter().map(|l| l.0).collect::<Vec<_>>();
        assert_eq!(lines("t"), ["timer 3", "test pixels", "stop"]);
        assert_eq!(lines("timer 4 tea"), ["timer 4 tea"]);
        assert_eq!(lines("timer 3"), ["timer 3"]);
        assert!(lines("").is_empty());
        // a tool this system doesn't have isn't offered
        assert_eq!(pick(list(), "te", &[], |t| t != "tests").len(), 0);
    }
}
