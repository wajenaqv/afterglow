//! What the reaction tests are made of: a wallpaper run headless on a
//! simulated clock, the spot that answers for a waiting app, and how two
//! frames differ.

use afterglow_native::apps::{Apps, Reaction, Rest};
use afterglow_native::headless::{FORMAT, Headless};
use afterglow_native::scenes::{self, Look, Opts, Target};
use std::collections::HashSet;

pub const W: u32 = 480;
pub const H: u32 = 270;
/// frames a second of the simulated clock
pub const FPS: f64 = 20.0;

/// A graphics device, or None (the test then says it skipped)
pub fn device() -> Option<Headless> {
    match Headless::new() {
        Ok(h) => Some(h),
        Err(e) => {
            eprintln!("skipped: {e}");
            None
        }
    }
}

/// The wallpapers to test: every one the app offers, or the ones AFTERGLOW_SCENE
/// names (one name, or several with commas between them: CI names a short list)
pub fn scenes_to_test() -> Vec<&'static scenes::Scene> {
    let Ok(only) = std::env::var("AFTERGLOW_SCENE") else {
        return scenes::offered().collect();
    };
    // a misspelt name would quietly test less
    only.split(',').map(|n| scenes::by_name(n.trim()).unwrap_or_else(|| panic!("AFTERGLOW_SCENE names no wallpaper: {n}"))).collect()
}

/// Options that keep a run repeatable: the big jelly's hue is random otherwise,
/// and the jellies' dice are clock-seeded unless given a seed
pub fn opts_for(scene: &scenes::Scene) -> Opts {
    let mut o = Opts::new();
    if scene.name.contains("jellyfish") {
        o.insert("seed".into(), "1".into());
    }
    if scene.name == "big-jellyfish" {
        o.insert("hue".into(), "2".into());
    }
    if scene.name == "dashboard" {
        // the made-up machine, not this computer, so runs are the same everywhere
        o.insert("data".into(), "demo".into());
    }
    o
}

/// One run's frames, RGBA, by the second each was drawn at
pub struct Shots(Vec<(f64, Vec<u8>)>);

impl Shots {
    pub fn at(&self, t: f64) -> &[u8] {
        &self.0.iter().find(|s| s.0 == t).unwrap_or_else(|| panic!("no frame was kept at {t} s")).1
    }
}

/// How `with` differs from `without` at `t`
pub fn diff_at(with: &Shots, without: &Shots, t: f64) -> Diff {
    diff(with.at(t), without.at(t))
}

/// Run `scene` from 0 s at FPS: the reactions in `script` arrive at their
/// times; keeps the frames at each of `at` (seconds, rising)
pub fn run(h: &Headless, scene: &scenes::Scene, script: &[(f64, Reaction)], at: &[f64]) -> Shots {
    // the clocks read a frozen now (test-only), so two runs are the same
    scenes::clocktime::freeze(Some(scenes::clocktime::reference_moment()));
    let gpu = h.gpu();
    let mut painter = (scene.make)(&gpu, target(), &opts_for(scene));
    let picture = h.picture(W, H);
    let mut apps = Apps::default();
    let mut out = Vec::new();
    let last = at.iter().copied().fold(0.0, f64::max);
    let mut k = 0u32;
    loop {
        let now = k as f64 / FPS;
        if now > last + 1e-9 {
            break;
        }
        for (when, r) in script {
            if *when <= now && *when > now - 1.0 / FPS + 1e-9 {
                apps.on(r.clone(), now);
            }
        }
        apps.tidy(now);
        painter.paint(&gpu, &picture.view, &Look { t: now + 20.0, now, apps: &apps, cursor: None });
        if let Some(a) = at.iter().find(|a| (**a - now).abs() < 0.5 / FPS) {
            out.push((*a, h.read(&picture)));
        } else if k % 100 == 0 {
            h.settle();
        }
        k += 1;
    }
    assert_eq!(out.len(), at.len(), "every frame asked for was drawn");
    Shots(out)
}

fn target() -> Target {
    Target { format: FORMAT, px_w: W, px_h: H, dpr: 1.0 }
}

/// Where the cursor is on a waiting app at `now`: looks every `step` px,
/// outwards from `near` (where its light is) until a spot answers, then at
/// what lies round that spot; the middle of the spots that answer
pub fn find(h: &Headless, scene: &scenes::Scene, apps: &Apps, now: f64, near: (f64, f64), step: u32) -> Option<(f32, f32)> {
    let gpu = h.gpu();
    let mut painter = (scene.make)(&gpu, target(), &opts_for(scene));
    let picture = h.picture(W, H);
    let mut n = 0;
    let mut answers = |cursor: Option<(u32, u32)>| {
        n += 1;
        if n % 200 == 0 {
            h.settle();
        }
        let cursor = cursor.map(|(x, y)| (x as f32, y as f32));
        painter.paint(&gpu, &picture.view, &Look { t: now + 20.0, now, apps, cursor }).is_some()
    };
    answers(None); // the first frame lays things out
    let away = |p: &(u32, u32), from: (f64, f64)| (p.0 as f64 - from.0).hypot(p.1 as f64 - from.1);
    let mut spots: Vec<(u32, u32)> = (step / 2..H).step_by(step as usize).flat_map(|y| (step / 2..W).step_by(step as usize).map(move |x| (x, y))).collect();
    spots.sort_by(|a, b| away(a, near).total_cmp(&away(b, near)));
    let first = spots.into_iter().find(|&p| answers(Some(p)))?;
    let (mut hits, mut tried) = (vec![first], HashSet::from([first]));
    let mut i = 0;
    while i < hits.len() {
        let (x, y) = hits[i];
        for p in [(x + step, y), (x.wrapping_sub(step), y), (x, y + step), (x, y.wrapping_sub(step))] {
            if p.0 < W && p.1 < H && tried.insert(p) && answers(Some(p)) {
                hits.push(p);
            }
        }
        i += 1;
    }
    h.settle();
    let count = hits.len() as f64;
    let middle = (hits.iter().map(|p| p.0 as f64).sum::<f64>() / count, hits.iter().map(|p| p.1 as f64).sum::<f64>() / count);
    // (a ring's middle may be off it)
    hits.into_iter().min_by(|a, b| away(a, middle).total_cmp(&away(b, middle))).map(|p| (p.0 as f32, p.1 as f32))
}

/// Rest the cursor at `at` from `from` on a fresh painter: how long until the
/// walls mark the app there seen (apps::Rest, as wall.rs does)? None: not in 2 s
pub fn rest(h: &Headless, scene: &scenes::Scene, mut apps: Apps, at: (f32, f32), from: f64) -> Option<f64> {
    let gpu = h.gpu();
    let mut painter = (scene.make)(&gpu, target(), &opts_for(scene));
    let picture = h.picture(W, H);
    // the cursor comes to a wallpaper that is already showing
    painter.paint(&gpu, &picture.view, &Look { t: from - 1.0 / FPS + 20.0, now: from - 1.0 / FPS, apps: &apps, cursor: None });
    let mut rest = Rest::default();
    (0..40).map(|k| k as f64 / FPS).find(|after| {
        let now = from + after;
        apps.tidy(now);
        let over = painter.paint(&gpu, &picture.view, &Look { t: now + 20.0, now, apps: &apps, cursor: Some(at) });
        rest.step(over, now).is_some()
    })
}

/// How one frame differs from another
#[derive(Debug, Clone, Copy)]
pub struct Diff {
    /// mean |a - b| over every pixel and channel, 0-255
    pub size: f64,
    /// what `a` adds over `b`, summed per channel (r, g, b)
    pub added: [f64; 3],
    /// the middle of the change, weighted by it (px)
    pub at: (f64, f64),
    /// how much lighter `a` is than `b`: mean of (r+g+b)/3, signed
    pub light: f64,
}

pub fn diff(a: &[u8], b: &[u8]) -> Diff {
    let (mut size, mut added, mut wx, mut wy, mut wsum, mut light) = (0.0, [0.0; 3], 0.0, 0.0, 0.0, 0.0);
    for (i, (p, q)) in a.chunks(4).zip(b.chunks(4)).enumerate() {
        let mut here = 0.0;
        for c in 0..3 {
            let d = p[c] as f64 - q[c] as f64;
            size += d.abs();
            here += d.abs();
            light += d / 3.0;
            if d > 0.0 {
                added[c] += d;
            }
        }
        if here > 0.0 {
            let (x, y) = ((i as u32 % W) as f64, (i as u32 / W) as f64);
            wx += x * here;
            wy += y * here;
            wsum += here;
        }
    }
    let n = (a.len() / 4) as f64;
    Diff { size: size / (n * 3.0), added, at: if wsum > 0.0 { (wx / wsum, wy / wsum) } else { (-1.0, -1.0) }, light: light / n }
}

/// Which channel `added` leans to most: 0 red, 1 green, 2 blue
pub fn leans(d: &Diff) -> usize {
    (0..3).max_by(|a, b| d.added[*a].total_cmp(&d.added[*b])).unwrap()
}

/// Keeps a check's problems and its known failures apart
pub struct Problems {
    /// which check, for its lines
    check: &'static str,
    list: Vec<String>,
    known: &'static [(&'static str, &'static str)],
    seen_known: Vec<String>,
}

impl Problems {
    pub fn new(check: &'static str, known: &'static [(&'static str, &'static str)]) -> Problems {
        Problems { check, list: Vec::new(), known, seen_known: Vec::new() }
    }
    pub fn add(&mut self, scene: &str, what: String) {
        match self.known.iter().find(|k| k.0 == scene) {
            Some(k) => {
                println!("known: {scene}: {}: {what} ({})", self.check, k.1);
                self.seen_known.push(scene.into());
            }
            None => self.list.push(format!("{scene}: {}: {what}", self.check)),
        }
    }
    /// Every problem; a known failure that no longer fails is one too
    pub fn finish(mut self) -> Vec<String> {
        if std::env::var("AFTERGLOW_SCENE").is_err() {
            for (name, why) in self.known {
                if !self.seen_known.iter().any(|s| s == name) {
                    self.list.push(format!("{name}: {} now passes: take it off the known list ({why})", self.check));
                }
            }
        }
        self.list
    }
}
