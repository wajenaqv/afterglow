//! The world map's geography: where a place on the Earth falls on the screen
//! (the whole world in the Natural Earth projection, with its curved sides,
//! or a plain grid of latitude and longitude for a crop), and where the sun
//! stands over the Earth at a given moment.

use std::f64::consts::PI;

/// The map runs from 80 north to 58 south (no land worth showing beyond)
pub const LAT_N: f64 = 80.0;
pub const LAT_S: f64 = -58.0;
const SPAN: f64 = LAT_N - LAT_S;
/// a cropped map is drawn a little taller than a plain grid would be
const STRETCH: f64 = 1.15;
/// The whole world is centred here, so its cut falls in the Bering Strait
/// (169 W): the one place where no continent is split
const WORLD_CENTRE: f64 = 11.1;
/// NASA's night-lights map: 0.1 degrees a pixel
pub const IW: usize = 3600;
pub const IH: usize = 1800;

// The Natural Earth projection (Savric and others, 2011): how wide the map is
// at latitude p (radians), and how far up that latitude sits.
fn ne_width(p: f64) -> f64 {
    let p2 = p * p;
    let p4 = p2 * p2;
    0.8707 - 0.131979 * p2 - 0.013791 * p4 + 0.003971 * p4 * p4 * p2 - 0.001529 * p4 * p4 * p4
}
fn ne_up(p: f64) -> f64 {
    let p2 = p * p;
    let p4 = p2 * p2;
    p * (1.007226 + 0.015085 * p2 - 0.044475 * p4 * p2 + 0.028874 * p4 * p4 - 0.005916 * p4 * p4 * p2)
}
const NE_HALF: f64 = PI * 0.8707;
/// The latitude that sits `y` up (ne_up turned round, by Newton's method)
fn ne_lat(y: f64) -> f64 {
    let mut p = y;
    for _ in 0..6 {
        let e = 1e-4;
        p -= (ne_up(p) - y) / ((ne_up(p + e) - ne_up(p - e)) / (2.0 * e));
    }
    p
}

/// The map on one screen: where it sits (CSS px) and what it shows
pub struct Map {
    /// the whole world (a landscape screen), else a crop that fills the screen
    pub whole: bool,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// the longitude in the middle, degrees
    lon0: f64,
    top: f64,
    bottom: f64,
}

impl Map {
    /// The map for a screen `w` by `h`. A portrait screen can't show the whole
    /// world at a readable size: it gets a crop centred on `lon_here`, moved
    /// down by `dy`.
    pub fn new(w: f64, h: f64, lon_here: f64, dy: f64) -> Map {
        let (top, bottom) = (ne_up(LAT_N.to_radians()), ne_up(LAT_S.to_radians()));
        if w >= h {
            let ratio = (top - bottom) / (2.0 * NE_HALF);
            let (mut mw, mut mh) = (w * 0.96, w * 0.96 * ratio);
            if mh > h * 0.86 {
                mh = h * 0.86;
                mw = mh / ratio;
            }
            return Map { whole: true, x: (w - mw) / 2.0, y: (h - mh) / 2.0 - h * 0.02, w: mw, h: mh, lon0: WORLD_CENTRE, top, bottom };
        }
        let mut mh = h * 0.92;
        let mut mw = mh * 360.0 / SPAN / STRETCH;
        if mw < w {
            mw = w;
            mh = mw * SPAN / 360.0 * STRETCH;
        }
        Map { whole: false, x: (w - mw) / 2.0, y: (h - mh) / 2.0 + dy, w: mw, h: mh, lon0: lon_here, top, bottom }
    }

    /// The latitude and longitude (degrees) at a point of the screen, or None off the map
    pub fn place(&self, px: f64, py: f64) -> Option<(f64, f64)> {
        let (u, v) = ((px - self.x) / self.w, (py - self.y) / self.h);
        if !(0.0..=1.0).contains(&v) {
            return None;
        }
        let (lat, off) = if self.whole {
            let p = ne_lat(self.top - v * (self.top - self.bottom));
            let l = (u - 0.5) * 2.0 * NE_HALF / ne_width(p);
            if l.abs() > PI {
                return None;
            }
            (p.to_degrees(), l.to_degrees())
        } else {
            (LAT_N - v * SPAN, (u - 0.5) * 360.0)
        };
        Some((lat, (self.lon0 + off + 540.0).rem_euclid(360.0) - 180.0))
    }

    /// How many pixels of NASA's map a character cell `cw` by `ch` covers at
    /// latitude `lat` (degrees): across and down. (On the rounded map a cell
    /// covers more longitude towards the poles.)
    pub fn footprint(&self, cw: f64, ch: f64, lat: f64) -> (f64, f64) {
        let across = IW as f64 * cw / self.w;
        if self.whole {
            (across * 0.8707 / ne_width(lat.to_radians()), IH as f64 / PI * (self.top - self.bottom) * ch / self.h)
        } else {
            (across, IH as f64 / 180.0 * SPAN * ch / self.h)
        }
    }
}

/// Where the sun is overhead: its latitude (the declination) and longitude, radians
pub struct Sun {
    dec: f64,
    pub lon: f64,
}

/// The sun `ms` milliseconds after the start of 1970 (the low-precision
/// formulas of the Astronomical Almanac: good to a fraction of a degree)
pub fn sun(ms: f64) -> Sun {
    let d = ms / 86_400_000.0 - 10957.5; // days since noon on 1 January 2000
    let g = (357.529 + 0.98560028 * d).to_radians();
    let q = 280.459 + 0.98564736 * d;
    let l = (q + 1.915 * g.sin() + 0.02 * (2.0 * g).sin()).to_radians();
    let e = (23.439 - 0.00000036 * d).to_radians();
    let ra = (e.cos() * l.sin()).atan2(l.cos());
    let dec = (e.sin() * l.sin()).asin();
    // the Earth's turn: Greenwich's sidereal time, as an angle
    let gmst = ((18.697374558 + 24.06570982441908 * d) % 24.0 * 15.0).to_radians();
    Sun { dec, lon: ra - gmst }
}

impl Sun {
    /// How high the sun stands over a place (radians in, degrees out): under 0 it has set
    pub fn height(&self, lat: f64, lon: f64) -> f64 {
        (lat.sin() * self.dec.sin() + lat.cos() * self.dec.cos() * (lon - self.lon).cos()).asin().to_degrees()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_world_is_centred_and_has_curved_sides() {
        let map = Map::new(1920.0, 1080.0, 60.0, 0.0);
        assert!(map.whole);
        // the equator is the widest line: its middle is the map's centre longitude
        let (lat, lon) = map.place(960.0, map.y + map.h * (map.top / (map.top - map.bottom))).unwrap();
        assert!(lat.abs() < 0.01 && (lon - WORLD_CENTRE).abs() < 0.01, "{lat} {lon}");
        // the top corners are outside the curved sides, the top's middle is 80 north
        assert!(map.place(map.x + 2.0, map.y + 2.0).is_none());
        assert!((map.place(960.0, map.y + 0.001).unwrap().0 - LAT_N).abs() < 0.01);
        assert!(map.place(960.0, map.y - 5.0).is_none());
    }

    #[test]
    fn a_portrait_screen_gets_a_crop_round_its_own_longitude() {
        let map = Map::new(1080.0, 1920.0, 60.0, 0.0);
        assert!(!map.whole);
        let (_, lon) = map.place(540.0, 960.0).unwrap();
        assert!((lon - 60.0).abs() < 1e-9);
        // it fills the screen from side to side
        assert!(map.place(1.0, 960.0).is_some() && map.place(1079.0, 960.0).is_some());
    }

    #[test]
    fn the_sun_is_where_the_almanac_says() {
        // 5 December 2026, 06:08 UTC: overhead near 22.4 south, 85.6 east
        let s = sun((20_792.0 * 86400.0 + 6.0 * 3600.0 + 8.0 * 60.0) * 1000.0);
        let lon = (s.lon.to_degrees() + 540.0).rem_euclid(360.0) - 180.0;
        assert!((s.dec.to_degrees() + 22.4).abs() < 0.3, "{}", s.dec.to_degrees());
        assert!((lon - 85.6).abs() < 1.0, "{lon}");
        // high over a place under it, set on the far side of the Earth
        assert!(s.height(s.dec, s.lon) > 89.0);
        assert!(s.height(-s.dec, s.lon + PI) < -89.0);
    }
}
