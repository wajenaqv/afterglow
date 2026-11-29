// Calendar: your meetings, for the calendar corner (Settings → corners;
// src/wallpapers/hovercorners.js draws them). Read through the Google and
// Microsoft sign-ins AfterGlow already has (connectors/oauth.rs), with
// read-only calendar access: Google calendar.readonly, Microsoft
// Calendars.ReadBasic (times and titles, no bodies or attendees).
//
// Only while some corner holds the calendar: every 5 minutes it reads from
// 12 hours ago to 2 days ahead, from each account that's signed in. Meetings
// stay in memory; titles never go to the log, and with "just busy" they're
// replaced before they reach the wallpaper. Every 30 s it also looks for a
// meeting that just started, for the optional pulse (hover.cal_warn).
//
// Times are milliseconds since 1970 (UTC); the wallpaper shows them in local
// time. All-day events carry their date ("2026-11-29") instead.

use std::collections::BTreeSet;
use std::sync::{Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::connectors::oauth;
use crate::host::Host;

const EVERY: Duration = Duration::from_secs(5 * 60);
const LOOK: Duration = Duration::from_secs(30);
const BEHIND_MS: i64 = 12 * 3600 * 1000;
const AHEAD_MS: i64 = 48 * 3600 * 1000;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Meeting {
    /// ms since 1970, UTC (0 for an all-day event)
    pub start: i64,
    pub end: i64,
    pub title: String,
    pub all_day: bool,
    /// an all-day event's date, "YYYY-MM-DD"; "" otherwise
    pub day: String,
    /// "google" or "outlook"
    pub source: &'static str,
}

/// Shared state (Tauri's `manage`)
#[derive(Default)]
pub struct Calendar {
    meetings: Mutex<Vec<Meeting>>,
    /// What Settings shows: "" when fine, else why there's nothing
    status: Mutex<String>,
    /// Per account ("gmail", "outlook"): what's wrong, "" when fine:
    /// "sign_in_again" (signed in before calendar access was asked for),
    /// "turn_on_api" (Google: the Calendar API is off in the person's own
    /// project), or the error in words
    problems: Mutex<std::collections::BTreeMap<&'static str, String>>,
    /// Starts already pulsed for (start ms)
    pulsed: Mutex<BTreeSet<i64>>,
    wake: (Mutex<bool>, Condvar),
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Some corner holds the calendar (and corners are on)
fn wanted(app: &AppHandle) -> bool {
    let host = app.state::<Host>();
    let s = host.settings.lock().unwrap();
    s.hover.on && s.hover.corners.values().any(|t| t == "calendar")
}

/// Look again now (a corner got the calendar, someone signed in)
pub fn nudge(app: &AppHandle) {
    let c = app.state::<Calendar>();
    *c.wake.0.lock().unwrap() = true;
    c.wake.1.notify_one();
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        let mut fetched: Option<Instant> = None;
        loop {
            if wanted(&app) {
                if fetched.is_none_or(|t| t.elapsed() >= EVERY) {
                    fetch(&app);
                    fetched = Some(Instant::now());
                }
                pulse_starts(&app);
            } else {
                fetched = None;
                app.state::<Calendar>().meetings.lock().unwrap().clear();
            }
            let c = app.state::<Calendar>();
            let (flag, bell) = &c.wake;
            let mut due = flag.lock().unwrap();
            if !*due {
                due = bell.wait_timeout(due, LOOK).unwrap().0;
            }
            if *due {
                fetched = None; // nudged: read again now
            }
            *due = false;
        }
    });
}

/// Read every signed-in account's meetings
fn fetch(app: &AppHandle) {
    let now = now_ms();
    let (from, to) = (iso(now - BEHIND_MS), iso(now + AHEAD_MS));
    let mut all = Vec::new();
    let mut problems = Vec::new();
    let mut per_account = std::collections::BTreeMap::new();
    let mut any = false;
    for (id, name) in [("gmail", "Google"), ("outlook", "Outlook")] {
        let Some(p) = oauth::provider(id) else { continue };
        let client = app.state::<Host>().settings.lock().unwrap().clients.get(id).cloned().unwrap_or_default();
        if client.client_id.trim().is_empty() || !oauth::signed_in(p) {
            continue;
        }
        any = true;
        let url = if id == "gmail" {
            format!("https://www.googleapis.com/calendar/v3/calendars/primary/events?timeMin={from}&timeMax={to}&singleEvents=true&orderBy=startTime&maxResults=60&fields=items(summary,status,start,end)")
        } else {
            format!("https://graph.microsoft.com/v1.0/me/calendarView?startDateTime={from}&endDateTime={to}&$orderby=start/dateTime&$top=60&$select=subject,start,end,isAllDay,isCancelled")
        };
        let problem = match oauth::get_json(p, &client, &url) {
            Ok(Some(v)) => {
                all.extend(if id == "gmail" { parse_google(&v) } else { parse_outlook(&v) });
                String::new()
            }
            Ok(None) => String::new(),
            // Google: the Calendar API is switched off in the person's own project
            Err(e) if e.contains("has not been used") || e.contains("accessNotConfigured") || e.contains("is disabled") => "turn_on_api".into(),
            // signed in before calendar access was asked for
            Err(e) if e.contains(" 403") || e.contains("insufficient") || e.contains("Forbidden") || e.contains("ACCESS_TOKEN_SCOPE") => "sign_in_again".into(),
            Err(e) => e.chars().take(120).collect(),
        };
        if !problem.is_empty() {
            problems.push(format!(
                "{name}: {}",
                match problem.as_str() {
                    "turn_on_api" => "turn on the Google Calendar API",
                    "sign_in_again" => "sign in again to allow the calendar",
                    other => other,
                }
            ));
        }
        per_account.insert(id, problem);
    }
    all.sort_by_key(|m| (if m.all_day { 0 } else { 1 }, m.start, m.day.clone()));
    let status = if !any { "no calendar yet: sign in to Google or Outlook on the apps page".to_string() } else { problems.join(" · ") };
    crate::alog!("afterglow: calendar: {} meetings{}", all.len(), if status.is_empty() { String::new() } else { format!(" ({status})") });
    let c = app.state::<Calendar>();
    *c.meetings.lock().unwrap() = all;
    *c.problems.lock().unwrap() = per_account;
    *c.status.lock().unwrap() = status;
}

fn parse_google(v: &serde_json::Value) -> Vec<Meeting> {
    v["items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|e| e["status"].as_str() != Some("cancelled"))
                .filter_map(|e| {
                    let title = e["summary"].as_str().unwrap_or("(no title)").to_string();
                    if let Some(day) = e["start"]["date"].as_str() {
                        return Some(Meeting { start: 0, end: 0, title, all_day: true, day: day.to_string(), source: "google" });
                    }
                    let start = parse_time(e["start"]["dateTime"].as_str()?)?;
                    let end = parse_time(e["end"]["dateTime"].as_str()?).unwrap_or(start);
                    Some(Meeting { start, end, title, all_day: false, day: String::new(), source: "google" })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_outlook(v: &serde_json::Value) -> Vec<Meeting> {
    v["value"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|e| e["isCancelled"].as_bool() != Some(true))
                .filter_map(|e| {
                    let title = e["subject"].as_str().unwrap_or("(no title)").to_string();
                    let raw = e["start"]["dateTime"].as_str()?;
                    if e["isAllDay"].as_bool() == Some(true) {
                        return Some(Meeting { start: 0, end: 0, title, all_day: true, day: raw.chars().take(10).collect(), source: "outlook" });
                    }
                    // Graph gives UTC unless asked otherwise ("timeZone": "UTC")
                    let start = parse_time(raw)?;
                    let end = e["end"]["dateTime"].as_str().and_then(parse_time).unwrap_or(start);
                    Some(Meeting { start, end, title, all_day: false, day: String::new(), source: "outlook" })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A meeting that started in the last minute: one pulse, in amber
fn pulse_starts(app: &AppHandle) {
    let warn = app.state::<Host>().settings.lock().unwrap().hover.cal_warn.clone();
    if warn != "pulse" {
        return;
    }
    let now = now_ms();
    let c = app.state::<Calendar>();
    let starting: Vec<i64> = c.meetings.lock().unwrap().iter().filter(|m| !m.all_day && m.start <= now && now - m.start < 60_000).map(|m| m.start).collect();
    for start in starting {
        if !c.pulsed.lock().unwrap().insert(start) {
            continue;
        }
        let sig = crate::signals::Signal { source: "calendar".into(), kind: "new".into(), count: None, colour: Some("#ffb340".into()), afterglow: Some(6.0), linger: Some(false) };
        let _ = crate::signals::handle_test(app, sig);
    }
    c.pulsed.lock().unwrap().retain(|s| now - s < 3_600_000);
}

/// For the corner: the meetings, titles replaced when the user wants "busy"
pub fn meetings_for_corner(app: &AppHandle) -> (Vec<Meeting>, String) {
    let busy = app.state::<Host>().settings.lock().unwrap().hover.cal_titles == "busy";
    let c = app.state::<Calendar>();
    let mut list = c.meetings.lock().unwrap().clone();
    if busy {
        for m in &mut list {
            m.title = "busy".into();
        }
    }
    (list, c.status.lock().unwrap().clone())
}

// ---- time, without a date library ----

/// Days since 1970-01-01 for a date (Howard Hinnant's days_from_civil)
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// The date for days since 1970 (civil_from_days)
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + if m <= 2 { 1 } else { 0 }, m, d)
}

/// "2026-11-29T10:00:00Z" for ms since 1970
fn iso(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (y, m, d) = civil_from_days(secs.div_euclid(86400));
    let t = secs.rem_euclid(86400);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", t / 3600, t / 60 % 60, t % 60)
}

/// ms since 1970 for "YYYY-MM-DDTHH:MM:SS[.fff][Z|±HH:MM]" (no zone = UTC)
pub fn parse_time(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' {
        return None;
    }
    let n = |a: usize, z: usize| s.get(a..z)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, se) = (n(0, 4)?, n(5, 7)?, n(8, 10)?, n(11, 13)?, n(14, 16)?, n(17, 19)?);
    let mut rest = &s[19..];
    if let Some(r) = rest.strip_prefix('.') {
        rest = r.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    let offset_min = match rest {
        "" | "Z" => 0,
        r if (r.starts_with('+') || r.starts_with('-')) && r.len() >= 6 => {
            let sign = if r.starts_with('-') { -1 } else { 1 };
            sign * (r.get(1..3)?.parse::<i64>().ok()? * 60 + r.get(4..6)?.parse::<i64>().ok()?)
        }
        _ => return None,
    };
    let secs = days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 + se - offset_min * 60;
    Some(secs * 1000)
}

// ---- Settings ----

/// One account, for the calendar panel: is it set up, signed in, working
#[derive(Serialize)]
pub struct CalendarAccount {
    /// the account's id on the apps page: "gmail" or "outlook"
    id: &'static str,
    name: &'static str,
    /// a client id is in (the apps page's guide was followed)
    set_up: bool,
    signed_in: bool,
    /// "" | "sign_in_again" | "turn_on_api" | the error in words
    problem: String,
}

#[derive(Serialize)]
pub struct CalendarState {
    accounts: Vec<CalendarAccount>,
    status: String,
    count: usize,
}

#[tauri::command]
pub fn calendar_state(app: AppHandle) -> CalendarState {
    let c = app.state::<Calendar>();
    let problems = c.problems.lock().unwrap().clone();
    let accounts = [("gmail", "Google"), ("outlook", "Outlook")]
        .into_iter()
        .map(|(id, name)| {
            let set_up = app.state::<Host>().settings.lock().unwrap().clients.get(id).is_some_and(|c| !c.client_id.trim().is_empty());
            let signed_in = set_up && oauth::provider(id).is_some_and(oauth::signed_in);
            CalendarAccount { id, name, set_up, signed_in, problem: if signed_in { problems.get(id).cloned().unwrap_or_default() } else { String::new() } }
        })
        .collect();
    CalendarState { accounts, status: c.status.lock().unwrap().clone(), count: c.meetings.lock().unwrap().len() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_parse_with_and_without_zones() {
        assert_eq!(parse_time("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_time("2026-11-29T10:00:00Z"), Some(1_795_946_400_000));
        // the same moment written in Dubai's time
        assert_eq!(parse_time("2026-11-29T14:00:00+04:00"), Some(1_795_946_400_000));
        // Microsoft Graph: seven decimals, no zone (UTC)
        assert_eq!(parse_time("2026-11-29T10:00:00.0000000"), Some(1_795_946_400_000));
        assert_eq!(parse_time("2026-11-29"), None);
    }

    #[test]
    fn iso_round_trips() {
        for ms in [0, 1_795_946_400_000, 951_782_400_000 /* 2000-02-29 */] {
            assert_eq!(parse_time(&iso(ms)), Some(ms));
        }
        assert_eq!(iso(1_795_946_400_000), "2026-11-29T10:00:00Z");
    }

    #[test]
    fn google_and_outlook_events_read_alike() {
        let g = serde_json::json!({"items": [
            {"summary": "standup", "status": "confirmed", "start": {"dateTime": "2026-11-29T14:00:00+04:00"}, "end": {"dateTime": "2026-11-29T14:15:00+04:00"}},
            {"summary": "gone", "status": "cancelled", "start": {"dateTime": "2026-11-29T15:00:00Z"}, "end": {"dateTime": "2026-11-29T16:00:00Z"}},
            {"summary": "holiday", "start": {"date": "2026-11-30"}, "end": {"date": "2026-12-01"}}
        ]});
        let gm = parse_google(&g);
        assert_eq!(gm.len(), 2);
        assert_eq!((gm[0].start, gm[0].end - gm[0].start), (1_795_946_400_000, 15 * 60_000));
        assert!(gm[1].all_day && gm[1].day == "2026-11-30");
        let o = serde_json::json!({"value": [
            {"subject": "standup", "isAllDay": false, "start": {"dateTime": "2026-11-29T10:00:00.0000000", "timeZone": "UTC"}, "end": {"dateTime": "2026-11-29T10:15:00.0000000", "timeZone": "UTC"}},
            {"subject": "off", "isCancelled": true, "isAllDay": false, "start": {"dateTime": "2026-11-29T11:00:00.0000000"}, "end": {"dateTime": "2026-11-29T12:00:00.0000000"}}
        ]});
        let om = parse_outlook(&o);
        assert_eq!(om.len(), 1);
        assert_eq!(om[0].start, gm[0].start);
    }
}
