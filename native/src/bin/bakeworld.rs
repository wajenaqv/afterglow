//! Makes the world map wallpaper's land and country picture (run by hand,
//! once; the result is in the repository):
//!
//!   cargo run --profile pictures --bin bakeworld -- <colour.jpg> <countries.geojson> <out dir>
//!
//!   colour.jpg          NASA's Black Marble 2016 in colour, 3600 x 1800
//!                       (0.1 degrees a pixel, the whole Earth, public domain):
//!                       unlit land shows faintly in it, the sea does not
//!   countries.geojson   Natural Earth's 1:110m countries (public domain)
//!
//! It writes `worldmap-land.png`, 1800 x 1800 greys (0.2 degrees a pixel): the
//! top half is the ground's brightness in that map (the sea is about 8, land
//! 10 and up, ice the brightest; kept up to GROUND_TOP), the bottom half which
//! country each place is in (0 none, else its line in
//! `worldmap-countries.txt`, from 1), and that list of three-letter codes. The night lights themselves ship
//! as NASA made them: `worldmap-lights.jpg` is the grey Black Marble 2016.

use std::path::Path;

/// the baked picture: 0.2 degrees a pixel
const BW: usize = 1800;
const BH: usize = 900;
/// Brightness above this is all the same to the wallpaper (it only asks
/// "land or sea", which is decided between 8.6 and 12), and a flat top makes
/// the picture a third of the size
const GROUND_TOP: f32 = 24.0;

/// One outline of a country: its rings (the first the outside, the rest holes)
/// and the box round it
struct Poly {
    rings: Vec<Vec<[f64; 2]>>,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 3 {
        return eprintln!("bakeworld <colour.jpg> <countries.geojson> <out dir>");
    }
    let out = Path::new(&args[2]);
    let colour = image::open(&args[0]).expect("the colour map").to_rgb8();
    assert_eq!((colour.width(), colour.height()), (3600, 1800), "the colour map is 3600 x 1800");
    let mut picture = vec![0u8; BW * BH * 2];

    // ---- the ground: a baked pixel is two by two of the map's ----
    for y in 0..BH {
        for x in 0..BW {
            let mut sum = 0.0;
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let p = colour.get_pixel((x * 2 + dx) as u32, (y * 2 + dy) as u32).0;
                sum += ((p[0] as u32 + p[1] as u32 + p[2] as u32) / 3) as f32;
            }
            picture[y * BW + x] = (sum / 4.0).min(GROUND_TOP).round() as u8;
        }
    }

    // ---- countries ----
    let text = std::fs::read_to_string(&args[1]).expect("the countries");
    let json: serde_json::Value = serde_json::from_str(&text).expect("GeoJSON");
    let mut codes = Vec::new();
    let mut countries: Vec<Vec<Poly>> = Vec::new();
    for feature in json["features"].as_array().expect("features") {
        codes.push(feature["properties"]["ADM0_A3"].as_str().expect("a code").to_string());
        let geometry = &feature["geometry"];
        // a Polygon is one outline, a MultiPolygon a list of them
        let outlines: Vec<&serde_json::Value> = if geometry["type"] == "Polygon" { vec![&geometry["coordinates"]] } else { geometry["coordinates"].as_array().expect("outlines").iter().collect() };
        let polys = outlines
            .into_iter()
            .map(|outline| {
                let rings: Vec<Vec<[f64; 2]>> = outline.as_array().expect("rings").iter().map(|ring| ring.as_array().expect("points").iter().map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]).collect()).collect();
                let (mut x0, mut x1, mut y0, mut y1) = (999.0f64, -999.0f64, 999.0f64, -999.0f64);
                for p in &rings[0] {
                    x0 = x0.min(p[0]);
                    x1 = x1.max(p[0]);
                    y0 = y0.min(p[1]);
                    y1 = y1.max(p[1]);
                }
                Poly { rings, x0, x1, y0, y1 }
            })
            .collect();
        countries.push(polys);
    }
    assert!(codes.len() < 255, "a country's number must fit a byte");
    for y in 0..BH {
        let lat = 90.0 - (y as f64 + 0.5) * 180.0 / BH as f64;
        for x in 0..BW {
            let lon = -180.0 + (x as f64 + 0.5) * 360.0 / BW as f64;
            let found = countries.iter().position(|polys| polys.iter().any(|p| lon >= p.x0 && lon <= p.x1 && lat >= p.y0 && lat <= p.y1 && inside(p, lon, lat)));
            picture[(BH + y) * BW + x] = found.map_or(0, |k| k as u8 + 1);
        }
    }

    image::GrayImage::from_raw(BW as u32, (BH * 2) as u32, picture).expect("the picture").save(out.join("worldmap-land.png")).expect("worldmap-land.png");
    std::fs::write(out.join("worldmap-countries.txt"), codes.join("\n") + "\n").expect("worldmap-countries.txt");
    println!("{} countries", codes.len());
}

/// Is (x, y) inside the outline: even-odd over all its rings, so holes count
fn inside(p: &Poly, x: f64, y: f64) -> bool {
    let mut inn = false;
    for ring in &p.rings {
        let mut b = ring.len() - 1;
        for a in 0..ring.len() {
            let ([xa, ya], [xb, yb]) = (ring[a], ring[b]);
            if (ya > y) != (yb > y) && x < (xb - xa) * (y - ya) / (yb - ya) + xa {
                inn = !inn;
            }
            b = a;
        }
    }
    inn
}
