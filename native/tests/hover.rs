//! Every wallpaper's hover test (WS10-3): with one app waiting, find where the
//! cursor is "on" it (the painter answers which waiting app is under the
//! cursor), then rest the cursor there on a simulated clock at 20 frames a
//! second: after 0.8 s the walls mark it seen (apps::Rest, as wall.rs does).
//!
//! Run twice: on the graphics card (needs an adapter, a software one will do:
//! AFTERGLOW_GPU=software; without one it says so and skips it) and on the
//! CPU renderer, for every wallpaper that has a CPU version (no adapter
//! needed). Run: cargo test --release --test hover

use afterglow_native::apps::{Apps, Reaction, Rest};
use afterglow_native::cpu::Frame;
use afterglow_native::headless::{FORMAT, Headless};
use afterglow_native::scenes::{self, Look, Opts, Target};

const W: u32 = 640;
const H: u32 = 360;
/// probes every STEP px (AFTERGLOW_PROBE_STEP: wider, for the software adapter in CI)
const STEP: u32 = 8;
fn step() -> u32 {
    std::env::var("AFTERGLOW_PROBE_STEP").ok().and_then(|v| v.parse().ok()).unwrap_or(STEP)
}
/// the app starts waiting at 0; the search is at 3 s, when every light is lit
const FIND_AT: f64 = 3.0;
/// wallpapers without waiting apps (cloud sea and paws, as on the web)
const NONE: [&str; 2] = ["cloudsea", "paws"];
/// known to fail, with why: reported, and flagged once they pass
const KNOWN: [(&str, &str); 0] = [];

/// A fresh painter for `scene` that paints a frame and answers which waiting
/// app is under the cursor: on the graphics card (`h`) or, without one, on the CPU
fn painter<'a>(h: Option<&'a Headless>, scene: &scenes::Scene) -> Option<Box<dyn FnMut(&Look) -> Option<String> + 'a>> {
    let to = Target { format: FORMAT, px_w: W, px_h: H, dpr: 1.0 };
    match h {
        Some(h) => {
            let gpu = h.gpu();
            let mut painter = (scene.make)(&gpu, to, &Opts::new());
            let picture = h.picture(W, H);
            let mut n = 0;
            Some(Box::new(move |look| {
                let over = painter.paint(&gpu, &picture.view, look);
                n += 1;
                if n % 200 == 0 {
                    h.settle();
                }
                over
            }))
        }
        None => {
            let mut painter = scene.make_cpu(to, &Opts::new())?;
            let mut frame = Frame::new(W as usize, H as usize);
            Some(Box::new(move |look| painter.paint_cpu(&mut frame, look)))
        }
    }
}

/// Where the cursor is on the waiting app at `now`: the middle of the spots
/// that answer, or None
fn find(h: Option<&Headless>, scene: &scenes::Scene, apps: &Apps, now: f64) -> Option<(f32, f32)> {
    let mut paint = painter(h, scene)?;
    let mut hits = Vec::new();
    let step = step();
    for y in (step / 2..H).step_by(step as usize) {
        for x in (step / 2..W).step_by(step as usize) {
            let cursor = Some((x as f32, y as f32));
            if paint(&Look { t: now + 20.0, now, apps, cursor }).is_some() {
                hits.push((x as f32, y as f32));
            }
        }
    }
    if let Some(h) = h {
        h.settle();
    }
    if hits.is_empty() {
        return None;
    }
    // the hit nearest the middle of them all (a ring's middle may be off it)
    let (mx, my) = hits.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
    let m = (mx / hits.len() as f32, my / hits.len() as f32);
    hits.into_iter().min_by(|a, b| (a.0 - m.0).hypot(a.1 - m.1).total_cmp(&(b.0 - m.0).hypot(b.1 - m.1)))
}

/// Rest the cursor at `at` from `from` on a fresh painter: when is it seen?
fn rest(h: Option<&Headless>, scene: &scenes::Scene, apps: &mut Apps, at: (f32, f32), from: f64) -> Option<f64> {
    let mut paint = painter(h, scene)?;
    let mut rest = Rest::default();
    let mut seen = None;
    for k in 0..40 {
        let now = from + k as f64 * 0.05;
        apps.tidy(now);
        let over = paint(&Look { t: now + 20.0, now, apps, cursor: Some(at) });
        if rest.step(over, now).is_some() {
            seen = Some(now - from);
            break;
        }
    }
    if let Some(h) = h {
        h.settle();
    }
    seen
}

#[test]
fn resting_on_a_waiting_app_marks_it_seen_on_every_wallpaper() {
    match Headless::new() {
        Ok(h) => check(Some(&h), "GPU"),
        Err(e) => eprintln!("GPU skipped: {e}"),
    }
}

#[test]
fn resting_on_a_waiting_app_marks_it_seen_on_the_cpu_renderer() {
    check(None, "CPU");
}

/// Every wallpaper on one path (the graphics card `h`, or the CPU's when None)
fn check(h: Option<&Headless>, path: &str) {
    // AFTERGLOW_SCENE: one wallpaper, or several with commas between them
    // (CI names a short list); without it, every wallpaper
    let only = std::env::var("AFTERGLOW_SCENE").ok();
    let names: Option<Vec<&str>> = only.as_deref().map(|o| o.split(',').map(str::trim).collect());
    for name in names.iter().flatten() {
        // a misspelt name would quietly test less
        assert!(scenes::ALL.iter().any(|s| s.name == *name), "AFTERGLOW_SCENE names no wallpaper: {name}");
    }
    let mut problems = Vec::new();
    let mut tried = Vec::new();
    for scene in scenes::ALL.iter().filter(|s| names.as_ref().is_none_or(|n| n.contains(&s.name))) {
        if h.is_none() && scene.make_cpu(Target { format: FORMAT, px_w: W, px_h: H, dpr: 1.0 }, &Opts::new()).is_none() {
            continue; // no CPU version (with its default options) yet
        }
        tried.push(scene.name);
        let mut apps = Apps::default();
        apps.on(Reaction::Lanterns(vec![("gmail".into(), [234, 67, 53])]), 0.0);
        apps.tidy(FIND_AT);
        let spot = find(h, scene, &apps, FIND_AT);
        if NONE.contains(&scene.name) {
            if spot.is_some() {
                problems.push(format!("{}: a waiting app answered, but it has none", scene.name));
            }
            continue;
        }
        let Some(at) = spot else {
            problems.push(format!("{}: no spot on the screen answers for the waiting app", scene.name));
            continue;
        };
        match rest(h, scene, &mut apps, at, FIND_AT) {
            Some(s) if s <= 0.85 + 1e-9 => println!("{path} {}: seen after {s:.2} s resting at {at:?}", scene.name),
            Some(s) => problems.push(format!("{}: seen only after {s:.2} s", scene.name)),
            None => problems.push(format!("{}: resting at {at:?} for 2 s never marked it seen (the spot moved away?)", scene.name)),
        }
    }
    let mut known = Vec::new();
    problems.retain(|p| match KNOWN.iter().find(|k| p.starts_with(&format!("{}:", k.0))) {
        Some(k) => {
            known.push(format!("known: {p} ({})", k.1));
            false
        }
        None => true,
    });
    for k in &known {
        println!("{path} {k}");
    }
    if only.is_none() {
        for (name, why) in KNOWN {
            if tried.contains(&name) && !known.iter().any(|k| k.starts_with(&format!("known: {name}:"))) {
                problems.push(format!("{name} now passes: take it off KNOWN ({why})"));
            }
        }
    }
    assert!(problems.is_empty(), "{path}:\n{}", problems.join("\n"));
}
