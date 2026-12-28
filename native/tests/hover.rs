//! Every wallpaper's hover test (WS10-3): with one app waiting, find where the
//! cursor is "on" it (the painter answers which waiting app is under the
//! cursor), then rest the cursor there on a simulated clock at 20 frames a
//! second: after 0.8 s the walls mark it seen (apps::Rest, as wall.rs does).
//!
//! On the CPU renderer (no graphics adapter needed); the reaction tests rest
//! the cursor the same way on the graphics card.
//! Run: cargo test --profile pictures --test hover

use afterglow_native::apps::{Apps, Reaction, Rest};
use afterglow_native::cpu::Frame;
use afterglow_native::headless::FORMAT;
use afterglow_native::scenes::{self, Look, Opts, Painter, Target};

const W: u32 = 640;
const H: u32 = 360;
/// probes every this many px (AFTERGLOW_PROBE_STEP: wider, for CI)
fn step() -> u32 {
    std::env::var("AFTERGLOW_PROBE_STEP").ok().and_then(|v| v.parse().ok()).unwrap_or(8)
}
/// the app starts waiting at 0; the search is at 3 s, when every light is lit
const FIND_AT: f64 = 3.0;
/// wallpapers without waiting apps (cloud sea and paws, as on the web)
const NONE: [&str; 2] = ["cloudsea", "paws"];

fn painter(scene: &scenes::Scene) -> Box<dyn Painter> {
    let to = Target { format: FORMAT, px_w: W, px_h: H, dpr: 1.0 };
    scene.make_cpu(to, &Opts::new()).unwrap_or_else(|| panic!("{} has no CPU version", scene.name))
}

/// Where the cursor is on the waiting app at `now`: the middle of the spots
/// that answer, or None
fn find(scene: &scenes::Scene, apps: &Apps, now: f64) -> Option<(f32, f32)> {
    let (mut painter, mut frame) = (painter(scene), Frame::new(W as usize, H as usize));
    let mut hits = Vec::new();
    let step = step();
    for y in (step / 2..H).step_by(step as usize) {
        for x in (step / 2..W).step_by(step as usize) {
            let cursor = Some((x as f32, y as f32));
            if painter.paint_cpu(&mut frame, &Look { t: now + 20.0, now, apps, cursor }).is_some() {
                hits.push((x as f32, y as f32));
            }
        }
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
fn rest(scene: &scenes::Scene, apps: &mut Apps, at: (f32, f32), from: f64) -> Option<f64> {
    let (mut painter, mut frame) = (painter(scene), Frame::new(W as usize, H as usize));
    let mut rest = Rest::default();
    (0..40).map(|k| k as f64 * 0.05).find(|after| {
        let now = from + after;
        apps.tidy(now);
        let over = painter.paint_cpu(&mut frame, &Look { t: now + 20.0, now, apps, cursor: Some(at) });
        rest.step(over, now).is_some()
    })
}

#[test]
fn resting_on_a_waiting_app_marks_it_seen_on_the_cpu_renderer() {
    // AFTERGLOW_SCENE: one wallpaper, or several with commas between them
    // (CI names a short list); without it, every wallpaper the app offers
    let scenes: Vec<&scenes::Scene> = match std::env::var("AFTERGLOW_SCENE") {
        // a misspelt name would quietly test less
        Ok(only) => only.split(',').map(|n| scenes::by_name(n.trim()).unwrap_or_else(|| panic!("AFTERGLOW_SCENE names no wallpaper: {n}"))).collect(),
        Err(_) => scenes::offered().collect(),
    };
    let mut problems = Vec::new();
    for scene in scenes {
        let mut apps = Apps::default();
        apps.on(Reaction::Lanterns(vec![("gmail".into(), [234, 67, 53])]), 0.0);
        apps.tidy(FIND_AT);
        let spot = find(scene, &apps, FIND_AT);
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
        match rest(scene, &mut apps, at, FIND_AT) {
            Some(s) if s <= 0.85 + 1e-9 => println!("{}: seen after {s:.2} s resting at {at:?}", scene.name),
            Some(s) => problems.push(format!("{}: seen only after {s:.2} s", scene.name)),
            None => problems.push(format!("{}: resting at {at:?} for 2 s never marked it seen (the spot moved away?)", scene.name)),
        }
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}
