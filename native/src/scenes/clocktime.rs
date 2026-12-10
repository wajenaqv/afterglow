//! The time and date for the clock wallpapers (what the web versions get from
//! `Date` and `Intl`): the local time, whether the system shows 12 or 24
//! hours, and the name of the place the time zone is called after.

use super::Opts;

#[derive(Clone, Copy, PartialEq)]
pub struct Moment {
    pub year: u32,
    /// 1 to 12
    pub month: u32,
    pub day: u32,
    /// 0 is Sunday
    pub weekday: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub ms: u32,
}

const DAYS: [&str; 7] = ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"];
const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];

/// Tests and stills only (the app never sets it): a moment that stands in for
/// now, and its time in ms since 1970. The reference stills show 10:08 on
/// 5 December 2026 (see `reference_moment`).
static FROZEN: std::sync::Mutex<Option<(Moment, f64)>> = std::sync::Mutex::new(None);

/// Freeze now at a moment (local time) and its ms since 1970, or let it run again (None)
pub fn freeze(at: Option<(Moment, f64)>) {
    *FROZEN.lock().unwrap_or_else(|p| p.into_inner()) = at;
}

fn frozen() -> Option<(Moment, f64)> {
    *FROZEN.lock().unwrap_or_else(|p| p.into_inner())
}

/// What the 0.1.24 reference stills show as now: Saturday 5 December 2026,
/// 10:08 in Dubai (UTC+4), as tools/references.js froze it
pub fn reference_moment() -> (Moment, f64) {
    let ms = (days_from_civil(2026, 12, 5) as f64 * 86400.0 + 6.0 * 3600.0 + 8.0 * 60.0) * 1000.0;
    (Moment { year: 2026, month: 12, day: 5, weekday: 6, hour: 10, minute: 8, second: 0, ms: 0 }, ms)
}

/// How far the local clock is ahead of UTC, minutes (the frozen clock's in tests)
pub fn utc_offset_minutes() -> f64 {
    let now = Moment::now();
    // what the local clock shows, as if it were UTC, tells how far it is from UTC
    let shown = days_from_civil(now.year as i64, now.month as i64, now.day as i64) as f64 * 86400.0 + (now.hour * 3600 + now.minute * 60 + now.second) as f64;
    ((shown - epoch_ms() / 1000.0) / 900.0).round() * 15.0 // zones are whole quarters of an hour
}

/// Milliseconds since 1970 (the frozen ones in tests)
pub fn epoch_ms() -> f64 {
    frozen().map_or_else(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0), |f| f.1)
}

impl Moment {
    #[cfg(windows)]
    pub fn now() -> Moment {
        if let Some((m, _)) = frozen() {
            return m;
        }
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        Moment { year: t.wYear as u32, month: t.wMonth as u32, day: t.wDay as u32, weekday: t.wDayOfWeek as u32, hour: t.wHour as u32, minute: t.wMinute as u32, second: t.wSecond as u32, ms: t.wMilliseconds as u32 }
    }
    #[cfg(target_os = "macos")]
    pub fn now() -> Moment {
        if let Some((m, _)) = frozen() {
            return m;
        }
        let (year, month, day, weekday, hour, minute, second, ms) = crate::mac::local_time();
        Moment { year, month, day, weekday, hour, minute, second, ms }
    }
    /// (neither Windows nor macOS: the time in UTC)
    #[cfg(not(any(windows, target_os = "macos")))]
    pub fn now() -> Moment {
        if let Some((m, _)) = frozen() {
            return m;
        }
        let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let (secs, days) = (since.as_secs() % 86400, since.as_secs() / 86400);
        // days since 1970 to a date (Howard Hinnant's civil_from_days)
        let z = days as i64 + 719468;
        let (era, doe) = (z.div_euclid(146097), z.rem_euclid(146097));
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
        Moment { year: year as u32, month: month as u32, day: (doy - (153 * mp + 2) / 5 + 1) as u32, weekday: ((days + 4) % 7) as u32, hour: (secs / 3600) as u32, minute: (secs / 60 % 60) as u32, second: (secs % 60) as u32, ms: since.subsec_millis() }
    }

    /// The local time at `ms` since 1970 (for times near now: it uses today's
    /// distance from UTC, so a meeting across a daylight-saving change is an hour off)
    pub fn at_ms(ms: f64) -> Moment {
        let now = Moment::now();
        let utc = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
        // what the local clock shows now, as if it were UTC, tells how far it is from UTC
        let shown = days_from_civil(now.year as i64, now.month as i64, now.day as i64) as f64 * 86400.0 + (now.hour * 3600 + now.minute * 60 + now.second) as f64;
        let offset = ((shown - utc) / 900.0).round() * 900.0; // zones are whole quarters of an hour
        let local = (ms / 1000.0 + offset).floor() as i64;
        let (days, secs) = (local.div_euclid(86400), local.rem_euclid(86400));
        let mut m = Moment::of_days(days);
        (m.hour, m.minute, m.second) = ((secs / 3600) as u32, (secs / 60 % 60) as u32, (secs % 60) as u32);
        m
    }

    /// A date, at midnight
    pub fn of_day(year: u32, month: u32, day: u32) -> Moment {
        Moment::of_days(days_from_civil(year as i64, month as i64, day as i64))
    }

    /// The date `days` after 1 January 1970 (Howard Hinnant's civil_from_days)
    fn of_days(days: i64) -> Moment {
        let z = days + 719468;
        let (era, doe) = (z.div_euclid(146097), z.rem_euclid(146097));
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
        Moment { year: year as u32, month: month as u32, day: (doy - (153 * mp + 2) / 5 + 1) as u32, weekday: (days + 4).rem_euclid(7) as u32, hour: 0, minute: 0, second: 0, ms: 0 }
    }

    /// The moment a still shows: 1 January 2026, the time from the still's clock (as the web's ?still&at=)
    pub fn still(at: f64) -> Moment {
        Moment { year: 2026, month: 1, day: 1, weekday: 4, hour: 9 + at.floor() as u32 % 12, minute: (at * 7.0).floor() as u32 % 60, second: 0, ms: 0 }
    }

    /// A still's moment when the wallpaper is one, else now
    /// A still's moment in ms since 1970, as the web's `new Date(...).getTime()`
    /// gives it: local time where the reference stills were made, Dubai (UTC+4).
    /// The styles that step with the clock (rain, heywajih) pick their characters from it.
    pub fn still_ms(&self) -> f64 {
        let days = days_from_civil(self.year as i64, self.month as i64, self.day as i64) as f64;
        (days * 86400.0 + (self.hour as f64 - 4.0) * 3600.0 + self.minute as f64 * 60.0 + self.second as f64) * 1000.0
    }

    pub fn of(opts: &Opts, t: f64) -> Moment {
        if opts.contains_key("still") { Moment::still(t) } else { Moment::now() }
    }

    /// "4:43" or "16:43"
    pub fn time_text(&self, twelve: bool) -> String {
        if twelve { format!("{}:{:02}", if self.hour % 12 == 0 { 12 } else { self.hour % 12 }, self.minute) } else { format!("{:02}:{:02}", self.hour, self.minute) }
    }
    pub fn period(&self) -> &'static str {
        if self.hour < 12 { "am" } else { "pm" }
    }
    /// "pm · sat, nov 21" (no am/pm in 24-hour time)
    pub fn date_text(&self, twelve: bool) -> String {
        let date = format!("{}, {} {}", &DAYS[self.weekday as usize % 7][..3], &MONTHS[(self.month as usize + 11) % 12][..3], self.day);
        if twelve { format!("{} · {date}", self.period()) } else { date }
    }
    /// "thursday, 1 january 2026"
    pub fn long_date(&self) -> String {
        format!("{}, {} {} {}", DAYS[self.weekday as usize % 7], self.day, MONTHS[(self.month as usize + 11) % 12], self.year)
    }
    pub fn weekday_name(&self) -> &'static str {
        DAYS[self.weekday as usize % 7]
    }
    pub fn month_name(&self) -> &'static str {
        MONTHS[(self.month as usize + 11) % 12]
    }
}

/// Days from 1 January 1970 to a date
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

/// 12-hour time for the clock's "hours" setting: "12" or "24" choose, else the system's
pub fn twelve_for(hours: &str) -> bool {
    match hours {
        "12" => true,
        "24" => false,
        _ => system_twelve(),
    }
}

/// 12-hour time? ?hours=12 or 24 choose, else the system's setting
pub fn twelve(opts: &Opts) -> bool {
    match opts.get("hours").map(String::as_str) {
        Some("12") => true,
        Some("24") => false,
        _ => system_twelve(),
    }
}

#[cfg(windows)]
fn system_twelve() -> bool {
    use windows::Win32::Globalization::GetLocaleInfoEx;
    const LOCALE_ITIME: u32 = 0x23; // "0": AM / PM, "1": 24 hours
    let mut text = [0u16; 4];
    let n = unsafe { GetLocaleInfoEx(windows::core::PCWSTR::null(), LOCALE_ITIME, Some(&mut text)) };
    n > 0 && text[0] == '0' as u16
}
#[cfg(target_os = "macos")]
fn system_twelve() -> bool {
    crate::mac::twelve_hours()
}
#[cfg(not(any(windows, target_os = "macos")))]
fn system_twelve() -> bool {
    false
}

/// The place the time zone is named after ("Europe/Amsterdam" -> "amsterdam"), or nothing
///
/// From Windows' own ICU (a plain C call), not WinRT's Calendar: windows-rs
/// keeps a WinRT class factory for the whole process, and one made on a walls
/// thread that has since ended can point into a library COM has unloaded. The
/// walls woken from sleep then crashed reading it (an access violation in the
/// clock's scene, 2026-12-06). Loaded when needed (icu.dll since Windows 10
/// 1903, icuin.dll before), so a Windows without it just shows no place.
#[cfg(windows)]
pub fn place() -> String {
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::core::{s, w};
    type DefaultZone = unsafe extern "C" fn(*mut u16, i32, *mut i32) -> i32;
    let zone = unsafe {
        let lib = LoadLibraryW(w!("icu.dll")).or_else(|_| LoadLibraryW(w!("icuin.dll")));
        let call = lib.ok().and_then(|lib| GetProcAddress(lib, s!("ucal_getDefaultTimeZone")));
        call.map(|f| {
            let f: DefaultZone = std::mem::transmute(f);
            let mut text = [0u16; 128];
            let mut status = 0i32; // U_ZERO_ERROR; above zero is a failure
            let n = f(text.as_mut_ptr(), text.len() as i32, &mut status);
            if status > 0 || n <= 0 { String::new() } else { String::from_utf16_lossy(&text[..(n as usize).min(text.len())]) }
        })
    }
    .unwrap_or_default();
    zone.rsplit('/').next().unwrap_or("").replace('_', " ").to_lowercase()
}
#[cfg(target_os = "macos")]
pub fn place() -> String {
    let zone = crate::mac::time_zone();
    zone.rsplit('/').next().unwrap_or("").replace('_', " ").to_lowercase()
}
#[cfg(not(any(windows, target_os = "macos")))]
pub fn place() -> String {
    String::new()
}

/// "#rrggbb" or "rrggbb" -> its colour, 0..255
pub fn parse_hex(s: Option<&String>) -> Option<[f64; 3]> {
    let s = s?.trim_start_matches('#');
    if s.len() != 6 || !s.is_ascii() {
        return None;
    }
    let part = |k: usize| u8::from_str_radix(&s[k..k + 2], 16).ok().map(|v| v as f64);
    Some([part(0)?, part(2)?, part(4)?])
}

/// The clock wallpaper's colours, [top, bottom] of its fade, 0..255 (clock.js PALETTES); green is the logo's
pub fn palette(opts: &Opts) -> [[f64; 3]; 2] {
    let solid = opts.get("fill").is_some_and(|f| f == "solid");
    match opts.get("tint").map(String::as_str) {
        Some("cool") => [[217.0, 245.0, 255.0], [63.0, 140.0, 255.0]],
        Some("grey") => [[245.0, 245.0, 245.0], [142.0, 148.0, 156.0]],
        Some("warm") => [[255.0, 227.0, 207.0], [255.0, 122.0, 77.0]],
        Some("green") => BRAND,
        Some("custom") => {
            let own = parse_hex(opts.get("colour")).unwrap_or([255.0; 3]);
            [own, if solid { own } else { parse_hex(opts.get("colour2")).unwrap_or(own) }]
        }
        _ => [[255.0, 225.0, 240.0], [185.0, 140.0, 255.0]],
    }
}
/// The logo's fade, white to the brand green (brand.css --logo-top, --logo-bottom)
pub const BRAND: [[f64; 3]; 2] = [[255.0, 255.0, 255.0], [51.0, 255.0, 153.0]];
/// brand.css --dim
pub const BRAND_DIM: [f64; 3] = [77.0, 143.0, 110.0];

#[cfg(test)]
mod tests {
    /// The zone's place, as the clock shows it ("dubai", "new york"), from any
    /// thread, again and again (the WinRT way crashed on a later thread)
    #[cfg(windows)]
    #[test]
    fn place_is_the_zone_city_from_any_thread() {
        let first = super::place();
        println!("place: {first:?}");
        assert!(!first.contains('/') && !first.contains('_') && first == first.to_lowercase());
        for _ in 0..3 {
            let again = std::thread::spawn(super::place).join().unwrap();
            assert_eq!(again, first);
        }
    }
}
