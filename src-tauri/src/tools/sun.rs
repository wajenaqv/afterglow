// When the sun sets and rises here, near enough for dimming the monitors
// (monitors.rs), without asking where "here" is: Windows' time zone names a
// part of the world, and a city in it stands for all of it. In a wide zone
// that is up to an hour off at its ends; "my times" is there for exact ones.

use afterglow_native::scenes::{sun_height, utc_offset_minutes};

/// Windows' name for a time zone, and a place in it: degrees north and east
const PLACES: &[(&str, f64, f64)] = &[
    ("Hawaiian Standard Time", 21.3, -157.9),
    ("Alaskan Standard Time", 61.2, -149.9),
    ("Pacific Standard Time", 37.8, -122.4),
    ("Pacific Standard Time (Mexico)", 32.5, -117.0),
    ("US Mountain Standard Time", 33.4, -112.1),
    ("Mountain Standard Time", 39.7, -105.0),
    ("Mountain Standard Time (Mexico)", 28.6, -106.1),
    ("Central Standard Time", 38.0, -92.0),
    ("Central Standard Time (Mexico)", 19.4, -99.1),
    ("Canada Central Standard Time", 50.4, -104.6),
    ("Central America Standard Time", 14.6, -90.5),
    ("Eastern Standard Time", 40.7, -76.0),
    ("Eastern Standard Time (Mexico)", 21.2, -86.8),
    ("US Eastern Standard Time", 39.8, -86.2),
    ("Cuba Standard Time", 23.1, -82.4),
    ("SA Pacific Standard Time", 4.7, -74.1),
    ("Venezuela Standard Time", 10.5, -66.9),
    ("Atlantic Standard Time", 44.6, -63.6),
    ("SA Western Standard Time", -16.5, -68.1),
    ("Pacific SA Standard Time", -33.4, -70.7),
    ("Paraguay Standard Time", -25.3, -57.6),
    ("Newfoundland Standard Time", 47.6, -52.7),
    ("E. South America Standard Time", -23.5, -46.6),
    ("Central Brazilian Standard Time", -15.6, -56.1),
    ("SA Eastern Standard Time", -3.7, -38.5),
    ("Bahia Standard Time", -13.0, -38.5),
    ("Argentina Standard Time", -34.6, -58.4),
    ("Montevideo Standard Time", -34.9, -56.2),
    ("Azores Standard Time", 37.7, -25.7),
    ("Greenwich Standard Time", 5.6, -0.2),
    ("GMT Standard Time", 52.5, -1.5),
    ("Morocco Standard Time", 33.6, -7.6),
    ("W. Europe Standard Time", 50.0, 9.0),
    ("Central Europe Standard Time", 48.2, 18.0),
    ("Central European Standard Time", 51.5, 19.5),
    ("Romance Standard Time", 47.0, 2.5),
    ("W. Central Africa Standard Time", 6.5, 3.4),
    ("South Africa Standard Time", -27.5, 27.0),
    ("Egypt Standard Time", 30.0, 31.2),
    ("E. Europe Standard Time", 47.0, 28.8),
    ("GTB Standard Time", 41.0, 25.0),
    ("FLE Standard Time", 55.0, 27.0),
    ("Israel Standard Time", 32.1, 34.8),
    ("Middle East Standard Time", 33.9, 35.5),
    ("Jordan Standard Time", 31.9, 35.9),
    ("Syria Standard Time", 33.5, 36.3),
    ("Turkey Standard Time", 39.9, 32.0),
    ("Arabic Standard Time", 33.3, 44.4),
    ("Arab Standard Time", 24.7, 46.7),
    ("Belarus Standard Time", 53.9, 27.6),
    ("Russian Standard Time", 55.8, 37.6),
    ("E. Africa Standard Time", -1.3, 36.8),
    ("Iran Standard Time", 35.7, 51.4),
    ("Arabian Standard Time", 25.2, 55.3),
    ("Azerbaijan Standard Time", 40.4, 49.9),
    ("Georgian Standard Time", 41.7, 44.8),
    ("Caucasus Standard Time", 40.2, 44.5),
    ("Russia Time Zone 3", 53.2, 50.1),
    ("Afghanistan Standard Time", 34.5, 69.2),
    ("West Asia Standard Time", 41.3, 69.2),
    ("Ekaterinburg Standard Time", 56.8, 60.6),
    ("Pakistan Standard Time", 30.0, 71.5),
    ("India Standard Time", 21.0, 78.5),
    ("Sri Lanka Standard Time", 6.9, 79.9),
    ("Nepal Standard Time", 27.7, 85.3),
    ("Central Asia Standard Time", 42.9, 74.6),
    ("Bangladesh Standard Time", 23.8, 90.4),
    ("Myanmar Standard Time", 16.8, 96.2),
    ("SE Asia Standard Time", 13.8, 104.0),
    ("N. Central Asia Standard Time", 55.0, 82.9),
    ("North Asia Standard Time", 56.0, 92.9),
    ("China Standard Time", 32.0, 115.0),
    ("Singapore Standard Time", 3.0, 104.0),
    ("W. Australia Standard Time", -32.0, 115.9),
    ("Taipei Standard Time", 25.0, 121.6),
    ("Ulaanbaatar Standard Time", 47.9, 106.9),
    ("North Asia East Standard Time", 52.3, 104.3),
    ("Tokyo Standard Time", 35.7, 138.0),
    ("Korea Standard Time", 37.0, 127.5),
    ("Yakutsk Standard Time", 62.0, 129.7),
    ("Cen. Australia Standard Time", -34.9, 138.6),
    ("AUS Central Standard Time", -12.5, 130.8),
    ("E. Australia Standard Time", -27.5, 153.0),
    ("AUS Eastern Standard Time", -36.0, 149.0),
    ("West Pacific Standard Time", -9.4, 147.2),
    ("Tasmania Standard Time", -42.9, 147.3),
    ("Vladivostok Standard Time", 43.1, 131.9),
    ("Central Pacific Standard Time", -9.4, 160.0),
    ("New Zealand Standard Time", -39.0, 175.0),
    ("Fiji Standard Time", -18.1, 178.4),
];

/// Local time now, hours from midnight
pub fn local_hours(ms: f64) -> f64 {
    ((ms / 60_000.0 + utc_offset_minutes()) / 60.0).rem_euclid(24.0)
}

/// Sunset and sunrise today, in local hours. A day without them (the far
/// north in summer or winter) gets ordinary evening hours.
pub fn sunset_and_sunrise(ms: f64) -> (f64, f64) {
    let offset = utc_offset_minutes();
    // a zone that isn't in the list: its clock says the longitude; most people live north
    let (lat, lon) = PLACES.iter().find(|p| p.0 == zone()).map_or((38.0, offset / 4.0), |p| (p.1, p.2));
    at(ms, offset, lat, lon).unwrap_or((21.0, 7.0))
}

fn at(ms: f64, offset: f64, lat: f64, lon: f64) -> Option<(f64, f64)> {
    let midnight = ((ms / 60_000.0 + offset) / 1440.0).floor() * 1440.0 - offset;
    // the sun is down once its upper edge is, seen through the air: -0.83 degrees
    let up = |m: f64| sun_height((midnight + m) * 60_000.0, lat, lon) > -0.83;
    let steps = 720;
    let turn = |rise: bool| (0..steps).map(|k| k as f64 * 2.0).find(|m| up(*m) != rise && up(m + 2.0) == rise).map(|m| (m + 1.0) / 60.0);
    Some((turn(false)?, turn(true)?))
}

#[cfg(windows)]
fn zone() -> String {
    use windows::Win32::System::Time::{DYNAMIC_TIME_ZONE_INFORMATION, GetDynamicTimeZoneInformation};
    let mut z = DYNAMIC_TIME_ZONE_INFORMATION::default();
    unsafe { GetDynamicTimeZoneInformation(&mut z) };
    let end = z.TimeZoneKeyName.iter().position(|c| *c == 0).unwrap_or(0);
    String::from_utf16_lossy(&z.TimeZoneKeyName[..end])
}
#[cfg(not(windows))]
fn zone() -> String {
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sunset_in_london_midsummer_and_midwinter() {
        // 21 June 2026, 12:00 UTC: 21:21 and 04:43 on summer time
        let (set, rise) = at(1_782_043_200_000.0, 60.0, 51.5, -0.13).unwrap();
        assert!((set - 21.36).abs() < 0.1 && (rise - 4.72).abs() < 0.1, "{set} {rise}");
        // 21 December 2026: 15:53 and 08:04
        let (set, rise) = at(1_797_854_400_000.0, 0.0, 51.5, -0.13).unwrap();
        assert!((set - 15.89).abs() < 0.1 && (rise - 8.06).abs() < 0.1, "{set} {rise}");
    }

    #[test]
    fn no_sunset_in_the_far_north_in_june() {
        assert_eq!(at(1_782_043_200_000.0, 120.0, 70.0, 25.0), None);
    }
}
