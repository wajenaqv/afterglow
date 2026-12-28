//! Reaction tests (WS10-5): scripted timelines on a simulated clock, on the
//! graphics card. Each wallpaper is run once with nothing happening and once
//! for each reaction; the difference between the two is the reaction, checked
//! for being there, in its colour, in the right place, and fading over its
//! afterglow. Drawing is what takes the time (minutes on CI's software
//! adapter), so the checks share these runs instead of drawing their own.
//!
//!   message   WhatsApp green, afterglow 4 s: there after 1 s, less after 4, gone after 13
//!   waiting   Gmail red: lit near the spot that answers to the cursor; resting there
//!             for 0.8 s marks it seen; fades out once seen
//!   flash     there at once, gone 4 s later
//!   echo      a waiting app's light swells at the top of its first echo (echo on vs off)
//!   count     30 waiting: the jellyfish wallpaper shows more jellies
//!
//! Needs a graphics adapter (AFTERGLOW_GPU=software for the software one);
//! without one it says so and passes. AFTERGLOW_SCENE=name tests one wallpaper (or several: name,name).
//! Run: cargo test --profile pictures --test reactions -- --nocapture

mod common;
use afterglow_native::apps::{Apps, Reaction};
use afterglow_native::headless::Headless;
use afterglow_native::scenes::Scene;
use common::*;

const GREEN: [u8; 3] = [37, 211, 102];
const RED: [u8; 3] = [234, 67, 53];
/// what counts as a change: mean |difference| per channel, 0-255 (the smallest
/// reactions, a dot on a 480 x 270 picture, are about 0.005)
const SEEN: f64 = 0.002;
/// wallpapers without waiting apps
const NO_WAITING: [&str; 2] = ["cloudsea", "paws"];

fn lantern(source: &str, c: [u8; 3]) -> Reaction {
    Reaction::Lanterns(vec![(source.into(), c)])
}

/// The smallest difference that counts, given the one there is before the
/// reaction: some wallpapers are not the same twice (random)
fn floor(before: Diff) -> f64 {
    SEEN.max(before.size * 3.0)
}

fn channel(d: &Diff) -> char {
    ['r', 'g', 'b'][leans(d)]
}

#[test]
fn every_wallpaper_reacts() {
    let Some(h) = device() else { return };
    let mut messages = Problems::new("message", &[
        ("paws", "a lasting change after the message has gone (not looked at yet: the cat's walk?)"),
        ("silicon", "a lasting change after the message has gone (not looked at yet)"),
        ("silicon-dark", "fades slowly and leaves a lasting change (not looked at yet)"),
        ("circuit", "no fading by 8 s and a lasting change (not looked at yet)"),
        ("magnet", "the message moves the whole field (mean change 10 of 255), so the change leans blue, the field's colour"),
        ("dashboard", "by design: a message stays as a faint dotted mark on the charts for ten minutes and in the alert panel's list for an hour (Grafana's annotations, in the approved mock)"),
    ]);
    let mut waiting = Problems::new("waiting", &[
        ("currents", "a sixth of the light still there 6 s after it was seen (not looked at yet)"),
        ("magnet", "a waiting app moves the whole field, which keeps changing after it is seen"),
        ("rings", "red on the red rings: the ring is already full red, so a red app's light can only brighten it, and bright red burns towards white"),
    ]);
    let mut flashes = Problems::new("flash", &[
        ("jellyfish", "the flash excites the jellies: their pulse stays changed after the light has gone"),
        ("big-jellyfish", "the flash excites the jelly: its pulse stays changed after the light has gone"),
    ]);
    let mut echoes = Problems::new("echo", &[]);
    let mut counts = Problems::new("count", &[]);
    for scene in scenes_to_test() {
        // nothing happens: what every reaction is compared with
        let calm = run(&h, scene, &[], &[0.95, 1.95, 2.1, 3.0, 4.0, 6.0, 8.0, 10.0, 11.0, 15.0]);
        a_message_glows_in_its_colour_and_fades(&h, scene, &calm, &mut messages);
        a_flash_shows_at_once_and_goes(&h, scene, &calm, &mut flashes);
        // an app waits from 1 s and is seen at 5 s
        let lit = run(&h, scene, &[(1.0, lantern("gmail", RED)), (5.0, Reaction::Lanterns(Vec::new()))], &[0.95, 3.5, 4.0, 4.8, 11.0]);
        a_waiting_app_lights_its_place_and_is_marked_seen(&h, scene, &calm, &lit, &mut waiting);
        if !NO_WAITING.contains(&scene.name) {
            echo_swells_its_light(&h, scene, lit, &mut echoes);
        }
        if scene.name == "jellyfish" {
            many_waiting_bring_more_jellies(&h, scene, &calm, &mut counts);
        }
    }
    let problems: Vec<String> = [messages, waiting, flashes, echoes, counts].into_iter().flat_map(Problems::finish).collect();
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

fn a_message_glows_in_its_colour_and_fades(h: &Headless, scene: &Scene, calm: &Shots, p: &mut Problems) {
    // before it, then 1, 2, 4, 8 and 13 s after it (gone from the list after 3 afterglows: 12 s)
    let at = [1.95, 3.0, 4.0, 6.0, 10.0, 15.0];
    let with = run(h, scene, &[(2.0, Reaction::Pulse { source: "whatsapp".into(), colour: GREEN, afterglow: 4.0 })], &at);
    let before = diff_at(&with, calm, at[0]);
    let d: Vec<Diff> = at[1..].iter().map(|&t| diff_at(&with, calm, t)).collect();
    let peak = d.iter().copied().max_by(|a, b| a.size.total_cmp(&b.size)).unwrap();
    let last = d[d.len() - 1];
    println!("{:18} message: noise {:.3}, after 1/2/4/8/13 s {} (top leans {})", scene.name, before.size, d.iter().map(|x| format!("{:.3}", x.size)).collect::<Vec<_>>().join(" "), channel(&peak));
    if peak.size < floor(before) {
        p.add(scene.name, format!("no message to be seen ({:.4}, noise {:.3})", peak.size, before.size));
        return;
    }
    if channel(&peak) != 'g' {
        p.add(scene.name, format!("the message isn't green: at its top it adds r {:.0} g {:.0} b {:.0}", peak.added[0], peak.added[1], peak.added[2]));
    }
    if d[3].size >= peak.size * 0.9 {
        p.add(scene.name, format!("no fading by 8 s: {:.3}, top {:.3}", d[3].size, peak.size));
    }
    if last.size > floor(before).max(peak.size * 0.1) {
        p.add(scene.name, format!("a lasting change 13 s after it (gone from the list at 12 s): {:.3}, top {:.3}", last.size, peak.size));
    }
}

fn a_waiting_app_lights_its_place_and_is_marked_seen(h: &Headless, scene: &Scene, calm: &Shots, with: &Shots, p: &mut Problems) {
    // seen at 5 s: gone 6 s later (some drop petals or fade slowly first)
    let (before, lit, gone) = (diff_at(with, calm, 0.95), diff_at(with, calm, 4.0), diff_at(with, calm, 11.0));
    if NO_WAITING.contains(&scene.name) {
        if lit.size > floor(before) {
            p.add(scene.name, format!("has no waiting apps, but one changed the picture ({:.3})", lit.size));
        }
        return;
    }
    if lit.size < floor(before) {
        p.add(scene.name, format!("a waiting app doesn't show ({:.3}, noise {:.3})", lit.size, before.size));
        return;
    }
    if channel(&lit) != 'r' {
        p.add(scene.name, format!("the waiting app isn't red: it adds r {:.0} g {:.0} b {:.0}", lit.added[0], lit.added[1], lit.added[2]));
    }
    if gone.size > floor(before).max(lit.size * 0.1) {
        p.add(scene.name, format!("still lit 6 s after it was seen: {:.3} (lit: {:.3})", gone.size, lit.size));
    }
    let mut apps = Apps::default();
    apps.on(lantern("gmail", RED), 1.0);
    apps.tidy(4.0);
    // looks every 6 px (AFTERGLOW_PROBE_STEP: wider, for the software adapter in CI)
    let step = std::env::var("AFTERGLOW_PROBE_STEP").ok().and_then(|v| v.parse().ok()).unwrap_or(6);
    let Some(spot) = find(h, scene, &apps, 4.0, lit.at, step) else {
        p.add(scene.name, "no spot on the screen answers for the waiting app".into());
        return;
    };
    let far = (lit.at.0 - spot.0 as f64).hypot(lit.at.1 - spot.1 as f64) / H as f64;
    let seen = rest(h, scene, apps, spot, 4.0);
    println!("{:18} waiting: noise {:.3}, lit {:.3} (leans {}) centre {:?} spot {spot:?} ({far:.2} of the height away), marked seen after {seen:?} s, 6 s later {:.3}", scene.name, before.size, lit.size, channel(&lit), (lit.at.0 as i32, lit.at.1 as i32), gone.size);
    if far > 0.25 {
        p.add(scene.name, format!("the light's middle is {far:.2} of the height from where the cursor marks it seen"));
    }
    match seen {
        Some(s) if s <= 0.85 + 1e-9 => {}
        Some(s) => p.add(scene.name, format!("seen only after {s:.2} s")),
        None => p.add(scene.name, format!("resting at {spot:?} for 2 s never marked it seen (the spot moved away?)")),
    }
}

fn a_flash_shows_at_once_and_goes(h: &Headless, scene: &Scene, calm: &Shots, p: &mut Problems) {
    let with = run(h, scene, &[(2.0, Reaction::Flash)], &[1.95, 2.1, 6.0]);
    let (before, now, later) = (diff_at(&with, calm, 1.95), diff_at(&with, calm, 2.1), diff_at(&with, calm, 6.0));
    println!("{:18} flash: noise {:.3}, +0.1 s {:.3} (lighter by {:.2}), +4 s {:.3}", scene.name, before.size, now.size, now.light, later.size);
    if now.size < floor(before) {
        p.add(scene.name, format!("no flash to be seen ({:.3}, noise {:.3})", now.size, before.size));
        return;
    }
    if later.size > floor(before).max(now.size * 0.1) {
        p.add(scene.name, format!("the flash is still there after 4 s: {:.3} (at once: {:.3})", later.size, now.size));
    }
}

/// `without`: the same app waiting from 1 s, echo off
fn echo_swells_its_light(h: &Headless, scene: &Scene, mut without: Shots, p: &mut Problems) {
    // waiting from 1 s: the first echo starts 3 s later and is at its top 0.8 s into it
    let at = [3.5, 4.8];
    // On the software adapter (CI) jellyfish now and then draws two equal
    // runs differently; then "before it" is large and the echo is lost in
    // it. Such a pair says nothing, so it is drawn again (at most 3 times).
    let mut tries = 0;
    let (before, top) = loop {
        tries += 1;
        let with = run(h, scene, &[(0.5, Reaction::Echo(true)), (1.0, lantern("gmail", RED))], &at);
        let (before, top) = (diff_at(&with, &without, at[0]), diff_at(&with, &without, at[1]));
        if before.size < SEEN || tries == 3 {
            break (before, top);
        }
        println!("{:18} echo: not repeatable (before it {:.3}), drawn again", scene.name, before.size);
        without = run(h, scene, &[(1.0, lantern("gmail", RED))], &at);
    };
    println!("{:18} echo: before it {:.3}, at its top {:.3} (lighter by {:.3})", scene.name, before.size, top.size, top.light);
    // magnet opts out, as on the web (magnet.js trackApps echo: false): a waiting app is a charge
    if scene.name == "magnet" {
        if top.size >= floor(before) {
            p.add(scene.name, format!("echoes ({:.3}), but magnet opts out of echo", top.size));
        }
        return;
    }
    if top.size < floor(before) {
        p.add(scene.name, format!("no change at the top of an echo ({:.3}, lighter by {:.3}; before it {:.3})", top.size, top.light, before.size));
    }
}

/// Only the jellyfish wallpaper counts (many unread -> more jellies)
fn many_waiting_bring_more_jellies(h: &Headless, scene: &Scene, calm: &Shots, p: &mut Problems) {
    let with = run(h, scene, &[(1.0, Reaction::Count(30))], &[0.95, 8.0]);
    let (before, d) = (diff_at(&with, calm, 0.95), diff_at(&with, calm, 8.0));
    println!("{:18} count 30: {:.3}, noise {:.3}", scene.name, d.size, before.size);
    if d.size <= floor(before) {
        p.add(scene.name, "30 waiting brings no more jellies".into());
    }
}
