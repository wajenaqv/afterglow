// Opening an app counts as seeing what waits there: when a window comes
// forward, its app's lantern goes out, and so do the lanterns of the jobs
// that report from that window (jobs::opened).
//
// Looked at once a second (jobs.rs), and only while something waits. Only a
// window that comes forward counts, not one that was in front already when
// something came in: with a terminal's tabs or an editor's panes, being in
// front doesn't mean you saw it.

use std::sync::Mutex;

use tauri::AppHandle;

use crate::connectors::source_of;
use crate::{jobs, platform, signals};

/// A window that comes forward with no key or mouse used for this long did so
/// by itself (seconds)
const BY_YOU: f64 = 10.0;

pub fn tick(app: &AppHandle) {
    /// The window in front at the last look (0: nothing waited then)
    static FRONT: Mutex<isize> = Mutex::new(0);
    let waiting = signals::all_lanterns(app);
    if waiting.is_empty() {
        *FRONT.lock().unwrap() = 0;
        return;
    }
    let now = platform::front_window();
    if now == 0 {
        return; // between two windows
    }
    let before = std::mem::replace(&mut *FRONT.lock().unwrap(), now);
    if before == 0 || before == now || platform::idle_seconds() > BY_YOU {
        return;
    }
    jobs::opened(app, now);
    let apps: Vec<String> = waiting.into_iter().map(|l| l.source).filter(|s| !s.starts_with(jobs::PREFIX)).collect();
    if apps.is_empty() {
        return;
    }
    let names: Vec<String> = platform::app_names(now).iter().map(|n| source_of(n)).collect();
    for source in apps {
        if names.iter().any(|n| same_app(&source, n)) {
            signals::dismiss_lantern(app.clone(), source);
        }
    }
}

/// Is this window's app (one of its names) the one that notified? The same
/// name, or one inside the other as whole words: Firefox notifies as "Mozilla
/// Firefox" and its program is "Firefox". Short words say too little ("app",
/// "code").
fn same_app(source: &str, name: &str) -> bool {
    let (short, long) = if source.len() <= name.len() { (source, name) } else { (name, source) };
    short == long || (short.len() >= 5 && format!("-{long}-").contains(&format!("-{short}-")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_apps_window_is_known_by_its_name() {
        let same = |source: &str, name: &str| same_app(source, &source_of(name));
        assert!(same("claude", "Claude"));
        assert!(same("teams", "ms-teams"));
        assert!(same("mozilla-firefox", "Firefox"));
        assert!(same("steam", "Steam Client WebHelper"));
        assert!(same("opera-gx-browser", "opera"));
        assert!(!same("gmail", "Google Chrome"));
        assert!(!same("claude-code", "Code"));
        assert!(!same("nvidia-app", "app"));
        assert!(!same("windows-security", "Windows Terminal"));
    }

    /// Whatever is in front: asking is safe, also for a window that isn't one
    #[test]
    fn names_of_any_window() {
        let _ = platform::app_names(platform::front_window());
        assert!(platform::app_names(0).is_empty());
    }
}
