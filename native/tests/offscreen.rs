//! Stills through the off-screen API (WS5-2, what Settings saves and
//! previews) against the 0.1.24 web references (test-references/manifest.json),
//! with the picture tests' measure: light within 3%, 32 x 18 boxes under 5%.
//!
//! The GPU references are drawn on the graphics card (render=gpu); the web
//! canvas references on the native CPU renderer, for the wallpapers that have
//! a CPU version (render=cpu). Prints every still and the totals; fails only
//! if the API errors or draws a different number of passes than the picture
//! tests' own path (`headless::still`) for the same stills, so a known look
//! difference (test-references/README.md, ws10 findings) isn't counted twice.
//!
//!   cargo test --profile pictures --test offscreen -- --ignored --nocapture
//!   AFTERGLOW_OFFSCREEN_ONLY=satin narrows it to names with "satin" in them

use afterglow_native::apps::Apps;
use afterglow_native::headless::{self, Headless, Measure};
use afterglow_native::offscreen::{Drawn, Offscreen};
use afterglow_native::scenes::{self, Opts, clocktime};
use serde_json::Value;

fn compare(a: &Measure, b: &Measure) -> (f64, f64) {
    let ratio = if b.light > 0.0 { a.light / b.light } else { 1.0 };
    let (mut d, mut m) = (0.0, 0.0);
    for (x, y) in a.rgb.iter().zip(&b.rgb) {
        let x = (x * 10.0).round() / 10.0;
        d += (x - y).abs();
        m += x.max(*y);
    }
    (ratio, if m > 0.0 { d / m } else { 0.0 })
}

fn passes(m: &Measure, r: &Measure) -> (bool, f64, f64) {
    let (ratio, diff) = compare(m, r);
    ((ratio - 1.0).abs() <= 0.03 && diff < 0.05, ratio, diff)
}

#[test]
#[ignore = "draws every reference still: run with --ignored (minutes)"]
fn offscreen_stills_match_the_web() {
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest: Value = serde_json::from_str(&std::fs::read_to_string(here.join("../test-references/manifest.json")).unwrap()).unwrap();
    let only = std::env::var("AFTERGLOW_OFFSCREEN_ONLY").ok();
    let Ok(gpu) = Headless::new() else {
        eprintln!("no graphics card: skipped");
        return;
    };
    let mut off = Offscreen::new();
    clocktime::freeze(Some(clocktime::reference_moment()));
    let (mut api_ok, mut path_ok, mut drawn, mut cpu_drawn) = (0, 0, 0, 0);
    for item in manifest["items"].as_array().unwrap() {
        let name = item["name"].as_str().unwrap();
        if only.as_ref().is_some_and(|o| !name.contains(o.as_str())) {
            continue;
        }
        let wall = item["wallpaper"].as_str().unwrap();
        let Some(scene) = scenes::by_name(wall) else { continue };
        let (w, h) = (item["size"][0].as_u64().unwrap() as u32, item["size"][1].as_u64().unwrap() as u32);
        let at = item["at"].as_f64().unwrap();
        let mut opts: Opts = item["options"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().map_or_else(|| v.to_string(), str::to_string))).collect();
        // (as pictures.rs: a still's big jelly wears hue floor(at * 7.3))
        if wall == "big-jellyfish" && !opts.contains_key("hue") {
            opts.insert("hue".into(), ((at * 7.3).floor() as i64 % 6 + 1).to_string());
        }
        let cpu = item["render"] == "cpu";
        if cpu && !afterglow_native::offscreen::cpu_can_draw(wall, &opts) {
            continue;
        }
        opts.insert("render".into(), if cpu { "cpu" } else { "gpu" }.into());
        let reference = Measure { light: item["light"].as_f64().unwrap(), gw: item["grid"]["w"].as_u64().unwrap() as usize, gh: item["grid"]["h"].as_u64().unwrap() as usize, rgb: item["grid"]["rgb"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect() };

        let shot = off.still(wall, &opts, w, h, 1.0, at).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(shot.on == Drawn::Cpu, cpu, "{name}: drawn on the wrong renderer ({:?})", shot.on);
        let (ok, ratio, diff) = passes(&headless::measure(&shot.rgba, w, h), &reference);
        drawn += 1;
        cpu_drawn += cpu as usize;
        api_ok += ok as usize;
        // the picture tests' own path, for the same still (GPU only: CPU stills have no such path)
        let path = if cpu { ok } else { passes(&headless::measure(&headless::still(&gpu, scene, &opts, w, h, 1.0, at, &Apps::default(), 10.0), w, h), &reference).0 };
        path_ok += path as usize;
        println!("{} {name}: light x{ratio:.3}, boxes {:.1}%{}", if ok { "ok  " } else { "DIFF" }, diff * 100.0, if ok != path { "  (the picture tests' path differs)" } else { "" });
    }
    println!("\noff-screen API: {api_ok} of {drawn} stills match the web ({cpu_drawn} on the CPU); the picture tests' path: {path_ok}");
    assert!(drawn > 0);
    // random-looking wallpapers can land either side of the line between two draws: allow a couple
    assert!(api_ok.abs_diff(path_ok) <= 3, "the API and the picture tests' path disagree: {api_ok} vs {path_ok}");
}
