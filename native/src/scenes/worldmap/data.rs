//! The world map's baked pictures (made by `src/bin/bakeworld.rs`): NASA's
//! night lights, the ground's brightness and the countries, and what one
//! character cell of the screen sees of them.

use super::geo::{IH, IW};

/// NASA's Black Marble 2016 in greys, 3600 x 1800 (0.1 degrees a pixel)
const LIGHTS: &[u8] = include_bytes!("../../../assets/worldmap-lights.jpg");
/// 1800 x 1800: the ground's brightness on top, each place's country below
const LAND: &[u8] = include_bytes!("../../../assets/worldmap-land.png");
/// the countries' three-letter codes, a line each: a country's number is its line, from 1
const CODES: &str = include_str!("../../../assets/worldmap-countries.txt");
/// the land picture: 0.2 degrees a pixel
const GW: usize = IW / 2;
const GH: usize = IH / 2;

/// The pictures, unpacked (about 10 MB: kept only while a screen is laid out)
pub struct Earth {
    lights: Vec<u8>,
    land: Vec<u8>,
}

/// What a cell sees of the lights and the ground
pub struct Seen {
    /// the lights' mean brightness over the cell, 0..255
    pub mean: f32,
    /// the brightest of nine points across it, 0..255
    pub peak: f32,
    /// how much of it has any light at all, 0..1
    pub lit: f32,
    /// the ground's mean brightness: about 8 on the sea, 10 and up on land
    pub ground: f32,
}

impl Earth {
    pub fn load() -> Earth {
        let lights = image::load_from_memory(LIGHTS).expect("the lights picture").into_luma8().into_raw();
        let land = image::load_from_memory(LAND).expect("the land picture").into_luma8().into_raw();
        assert_eq!((lights.len(), land.len()), (IW * IH, GW * GH * 2));
        Earth { lights, land }
    }

    /// The cell centred on (`lat`, `lon`) degrees that covers `wx` by `wy`
    /// pixels of the lights picture
    pub fn see(&self, lat: f64, lon: f64, wx: f64, wy: f64) -> Seen {
        let (ix, iy) = ((lon + 180.0) / 360.0 * IW as f64, (90.0 - lat) / 180.0 * IH as f64);
        // the whole pixels the cell touches, at least one
        let x0 = ((ix - wx / 2.0).floor().max(0.0) as usize).min(IW - 1);
        let x1 = ((ix + wx / 2.0).ceil().max(0.0) as usize).clamp(x0 + 1, IW);
        let y0 = ((iy - wy / 2.0).floor().max(0.0) as usize).min(IH - 1);
        let y1 = ((iy + wy / 2.0).ceil().max(0.0) as usize).clamp(y0 + 1, IH);
        let (mut sum, mut lit) = (0u32, 0u32);
        for y in y0..y1 {
            for &v in &self.lights[y * IW + x0..y * IW + x1] {
                sum += v as u32;
                lit += (v > 2) as u32; // the dark of the picture is 0 to 2
            }
        }
        let n = ((x1 - x0) * (y1 - y0)) as f32;
        let mut peak = 0u8;
        for a in -1..=1 {
            for b in -1..=1 {
                // sideways the map goes round; up and down it stops
                let x = (ix + a as f64 * wx / 3.0).floor().rem_euclid(IW as f64) as usize;
                let y = ((iy + b as f64 * wy / 3.0).floor().max(0.0) as usize).min(IH - 1);
                peak = peak.max(self.lights[y * IW + x]);
            }
        }
        // the same box in the land picture, which is half the size
        let (gx0, gy0) = (x0 / 2, y0 / 2);
        let (gx1, gy1) = (x1.div_ceil(2).clamp(gx0 + 1, GW), y1.div_ceil(2).clamp(gy0 + 1, GH));
        let mut ground = 0u32;
        for y in gy0..gy1 {
            ground += self.land[y * GW + gx0..y * GW + gx1].iter().map(|&v| v as u32).sum::<u32>();
        }
        Seen { mean: sum as f32 / n, peak: peak as f32, lit: lit as f32 / n, ground: ground as f32 / ((gx1 - gx0) * (gy1 - gy0)) as f32 }
    }

    /// The number of the country at a place (0: none, the sea)
    pub fn country(&self, lat: f64, lon: f64) -> u8 {
        let x = (((lon + 180.0) / 360.0 * GW as f64).max(0.0) as usize).min(GW - 1);
        let y = (((90.0 - lat) / 180.0 * GH as f64).max(0.0) as usize).min(GH - 1);
        self.land[(GH + y) * GW + x]
    }
}

/// The number of the country with this three-letter code
pub fn number(code: &str) -> Option<u8> {
    CODES.lines().position(|line| line == code).map(|k| k as u8 + 1)
}

/// How many countries there are
pub fn countries() -> usize {
    CODES.lines().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cities_are_bright_seas_are_dark_and_countries_are_where_they_are() {
        let earth = Earth::load();
        // Tokyo: bright, on land, in Japan
        let tokyo = earth.see(35.7, 139.7, 8.0, 8.0);
        assert!(tokyo.mean > 100.0 && tokyo.peak > 200.0 && tokyo.lit > 0.9, "{} {} {}", tokyo.mean, tokyo.peak, tokyo.lit);
        assert_eq!(earth.country(36.0, 139.0), number("JPN").unwrap());
        // the middle of the South Pacific: dark water
        let sea = earth.see(-40.0, -130.0, 8.0, 8.0);
        assert!(sea.mean < 2.0 && sea.lit < 0.01 && sea.ground < 8.6, "{} {} {}", sea.mean, sea.lit, sea.ground);
        assert_eq!(earth.country(-40.0, -130.0), 0);
        // the Sahara: land with no light
        let sand = earth.see(23.0, 12.0, 8.0, 8.0);
        assert!(sand.ground > 12.0 && sand.mean < 2.0, "{} {}", sand.ground, sand.mean);
        // a few more countries by a place well inside each
        for (code, lat, lon) in [("IND", 22.0, 79.0), ("DEU", 51.0, 10.0), ("MAR", 32.0, -6.0), ("SAU", 24.0, 45.0), ("NZL", -44.0, 170.5), ("ARG", -35.0, -65.0)] {
            assert_eq!(earth.country(lat, lon), number(code).unwrap(), "{code}");
        }
        // the edges of the picture don't reach outside it
        earth.see(89.99, 179.99, 30.0, 30.0);
        earth.see(-89.99, -180.0, 30.0, 30.0);
    }
}
