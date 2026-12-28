// Screen tests: plain pictures over a whole monitor that show what it gets
// wrong (a dead pixel, light leaking in, burn-in). Space or the right arrow
// goes on, the left one back, Esc or a right click ends it. In "dead pixels" a
// click marks a dot, so it can be found again; the marks last until AfterGlow
// quits. Colours change only when asked for, over a third of a second, and
// nothing flickers.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use afterglow_native::glass::{Event, Look, Pane, Takes};
use afterglow_native::overlay::draw::Type;
use afterglow_native::toolart;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use super::{Tools, glass, one_of, screens};

/// id, name, what to look for while it runs, its pictures
const TESTS: &[(&str, &str, &str, &[Step])] = &[
    ("pixels", "dead pixels", "click a dot that doesn't match to mark it", &[Step::Flat(0xffffff), Step::Flat(0xff0000), Step::Flat(0x00ff00), Step::Flat(0x0000ff), Step::Flat(0x000000)]),
    ("bleed", "backlight bleed", "look at the edges and corners", &[Step::Flat(0x000000)]),
    ("even", "even light", "look for patches and stripes", &[Step::Flat(0x1a1a1a), Step::Flat(0x404040), Step::Flat(0x737373), Step::Flat(0xa6a6a6), Step::Flat(0xd9d9d9)]),
    ("bands", "smooth shades", "look for steps", &[Step::Ramp(0xffffff), Step::Ramp(0xff0000), Step::Ramp(0x00ff00), Step::Ramp(0x0000ff)]),
    ("ghosts", "burn-in", "look for shadows of old pictures", &[Step::Flat(0x808080), Step::Flat(0xc00000)]),
];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Step {
    Flat(u32),
    /// from black on the left to this on the right
    Ramp(u32),
}

fn rgb(c: u32) -> [u8; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

/// Which monitor to test: "all", or its number
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Prefs {
    pub on: String,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { on: "all".into() }
    }
}

impl Prefs {
    pub fn tidy(self) -> Prefs {
        Prefs { on: one_of(&self.on, &["all", "1", "2", "3", "4", "5", "6"]) }
    }
}

/// Pane numbers: two layers a monitor (the old picture under the new one),
/// then the line of help, then the marks
const LAYERS: u32 = glass::TESTS;
const HELP: u32 = glass::TESTS + 40;
const MARKS: u32 = glass::TESTS + 50;
const MARKS_MAX: usize = 40;
const FADE: Duration = Duration::from_millis(350);
const HELP_SECS: f32 = 3.4;

#[derive(Clone, Copy, PartialEq)]
struct Mark {
    /// the monitor's number from 0, and where on it (its px)
    screen: usize,
    x: i32,
    y: i32,
}

struct Running {
    test: usize,
    step: usize,
    /// the monitors being tested, by number
    on: Vec<(usize, screens::Screen)>,
    /// which of the two layers is on top
    top: u32,
    /// one for each test started, so an old help line's fade stops
    serial: u64,
}

#[derive(Default)]
pub struct State {
    running: Mutex<Option<Running>>,
    marks: Mutex<Vec<Mark>>,
}

/// Start one. `id`: a test, or the beginning of its id or name
pub fn begin(app: &AppHandle, id: &str) -> Result<&'static str, String> {
    let id = id.trim();
    let test = TESTS.iter().position(|(t, name, ..)| t.starts_with(id) || name.starts_with(id)).ok_or("no test by that name")?;
    end(app);
    let which = super::prefs(app).tests.on;
    let mut on: Vec<(usize, screens::Screen)> = screens::all(app).into_iter().enumerate().collect();
    // (a monitor that's gone since: all of them)
    if let Some(one) = which.parse::<usize>().ok().and_then(|n| on.get(n.checked_sub(1)?).copied()) {
        on = vec![one];
    }
    static SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let serial = SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    *app.state::<Tools>().tests.running.lock().unwrap() = Some(Running { test, step: 0, on, top: 0, serial });
    crate::alog!("afterglow: screen test: {}", TESTS[test].0);
    draw(app);
    help(app, serial);
    super::changed(app);
    Ok(TESTS[test].1)
}

/// One on, or back; past the last one it's over
fn go(app: &AppHandle, by: i32) {
    let over = {
        let tools = app.state::<Tools>();
        let mut running = tools.tests.running.lock().unwrap();
        let Some(r) = running.as_mut() else { return };
        let next = r.step as i32 + by;
        if next < 0 {
            return;
        }
        r.step = next as usize;
        r.top ^= 1;
        r.step >= TESTS[r.test].3.len()
    };
    if over {
        end(app);
    } else {
        draw(app);
        super::changed(app);
    }
}

pub fn end(app: &AppHandle) {
    let Some(r) = app.state::<Tools>().tests.running.lock().unwrap().take() else { return };
    glass::with(app, |g| {
        g.drop_pane(HELP);
        (0..MARKS_MAX as u32).for_each(|k| g.drop_pane(MARKS + k));
    });
    // the wallpaper comes back the way it went
    fade(app, r.on.iter().map(|(i, _)| LAYERS + *i as u32 * 2 + r.top).collect(), false);
    glass::with(app, |g| r.on.iter().for_each(|(i, _)| (0..2).for_each(|k| g.drop_pane(LAYERS + *i as u32 * 2 + k))));
    super::changed(app);
}

/// Fade some panes in or out, waiting until it's done
fn fade(app: &AppHandle, ids: Vec<u32>, into: bool) {
    let t0 = Instant::now();
    loop {
        let t = (t0.elapsed().as_secs_f32() / FADE.as_secs_f32()).min(1.0);
        let a = glass::byte(if into { t } else { 1.0 - t });
        glass::with(app, |g| ids.iter().for_each(|id| g.alpha(*id, a)));
        if t >= 1.0 {
            return;
        }
        std::thread::sleep(Duration::from_millis(16));
    }
}

/// The step it's on: the new picture fades in over the old one
fn draw(app: &AppHandle) {
    let (step, on, top) = {
        let tools = app.state::<Tools>();
        let running = tools.tests.running.lock().unwrap();
        let Some(r) = running.as_ref() else { return };
        (TESTS[r.test].3[r.step], r.on.clone(), r.top)
    };
    let id = |i: usize| LAYERS + i as u32 * 2 + top;
    glass::with(app, |g| {
        for (i, s) in &on {
            let look = match step {
                Step::Flat(c) => Look::Fill(rgb(c)),
                Step::Ramp(c) => Look::Picture(toolart::ramp(s.w, s.h, rgb(c)).px),
            };
            // (made anew each time, so it lies over the old one and has the keyboard)
            g.drop_pane(id(*i));
            g.put(id(*i), Pane { x: s.x, y: s.y, w: s.w, h: s.h, alpha: 0, look, takes: Takes::All });
        }
    });
    fade(app, on.iter().map(|(i, _)| id(*i)).collect(), true);
    glass::with(app, |g| on.iter().for_each(|(i, _)| g.drop_pane(LAYERS + *i as u32 * 2 + (top ^ 1))));
    marks(app);
}

/// The one line of help, on the first monitor tested, gone after a few seconds
fn help(app: &AppHandle, serial: u64) {
    let (tip, s) = {
        let tools = app.state::<Tools>();
        let running = tools.tests.running.lock().unwrap();
        let Some((r, (_, s))) = running.as_ref().and_then(|r| Some((r, *r.on.first()?))) else { return };
        (TESTS[r.test].2, s)
    };
    let app = app.clone();
    std::thread::spawn(move || {
        let art = toolart::help(&mut Type::default(), s.scale as f32, tip, super::focus::GREEN.map(|c| c as f32));
        let (x, y) = (s.x + (s.w as i32 - art.w as i32) / 2, s.y + (s.h as f64 * 0.82) as i32);
        glass::with(&app, |g| g.put(HELP, glass::picture(x, y, art, 1.0)));
        let t0 = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(30));
            let now = app.state::<Tools>().tests.running.lock().unwrap().as_ref().map(|r| r.serial);
            if now != Some(serial) {
                return; // over, or another has begun (and took this line down)
            }
            let t = t0.elapsed().as_secs_f32();
            if t >= HELP_SECS {
                break;
            }
            glass::with(&app, |g| g.alpha(HELP, glass::byte((HELP_SECS - t) / 0.8)));
        }
        glass::with(&app, |g| g.drop_pane(HELP));
    });
}

/// Rings round the marked dots, while "dead pixels" runs
fn marks(app: &AppHandle) {
    let tools = app.state::<Tools>();
    let on = match tools.tests.running.lock().unwrap().as_ref() {
        Some(r) if r.test == 0 => r.on.clone(),
        _ => Vec::new(),
    };
    let marks = tools.tests.marks.lock().unwrap().clone();
    glass::with(app, |g| {
        for k in 0..MARKS_MAX {
            let id = MARKS + k as u32;
            g.drop_pane(id);
            let Some((m, s)) = marks.get(k).and_then(|m| Some((m, on.iter().find(|(i, _)| *i == m.screen)?.1))) else { continue };
            let art = toolart::mark(s.scale as f32);
            let half = art.w as i32 / 2;
            g.put(id, glass::picture(s.x + m.x - half, s.y + m.y - half, art, 1.0));
        }
    });
}

/// A click or key on one of its panes
pub fn heard(app: &AppHandle, e: Event) {
    match e {
        Event::Key(_, "space" | "right" | "enter") => go(app, 1),
        Event::Key(_, "left") => go(app, -1),
        Event::Key(..) | Event::Cancel(_) => end(app),
        Event::Click(id, x, y) => {
            let tools = app.state::<Tools>();
            let near = {
                let running = tools.tests.running.lock().unwrap();
                let Some(r) = running.as_ref() else { return };
                if r.test != 0 {
                    drop(running);
                    return go(app, 1);
                }
                let screen = ((id - LAYERS) / 2) as usize;
                let scale = r.on.iter().find(|(i, _)| *i == screen).map_or(1.0, |(_, s)| s.scale);
                (screen, 12.0 * scale)
            };
            toggle_mark(&mut tools.tests.marks.lock().unwrap(), Mark { screen: near.0, x, y }, near.1);
            marks(app);
            super::changed(app);
        }
    }
}

/// Mark a dot, or take away the mark that's there
fn toggle_mark(marks: &mut Vec<Mark>, m: Mark, reach: f64) {
    let there = marks.iter().position(|o| o.screen == m.screen && ((o.x - m.x) as f64).hypot((o.y - m.y) as f64) < reach);
    match there {
        Some(i) => {
            marks.remove(i);
        }
        None if marks.len() < MARKS_MAX => marks.push(m),
        None => {}
    }
}

/// The sidebar's word
pub fn word(app: &AppHandle) -> (String, bool) {
    let tools = app.state::<Tools>();
    if tools.tests.running.lock().unwrap().is_some() {
        return ("testing".into(), true);
    }
    match tools.tests.marks.lock().unwrap().len() {
        0 => (String::new(), false),
        n => (format!("{n} ◆"), false),
    }
}

pub fn state(app: &AppHandle) -> Value {
    let tools = app.state::<Tools>();
    let running = tools.tests.running.lock().unwrap().as_ref().map(|r| json!({ "id": TESTS[r.test].0, "name": TESTS[r.test].1, "step": r.step + 1, "of": TESTS[r.test].3.len() }));
    let screens = screens::all(app);
    let marks = tools.tests.marks.lock().unwrap();
    let per: Vec<usize> = (0..screens.len()).map(|i| marks.iter().filter(|m| m.screen == i).count()).collect();
    json!({ "running": running, "marks": per })
}

pub fn act(app: &AppHandle, what: &str) -> Result<Value, String> {
    match what {
        "next" => go(app, 1),
        "stop" => end(app),
        "clear" => {
            app.state::<Tools>().tests.marks.lock().unwrap().clear();
            marks(app);
        }
        id => {
            begin(app, id)?;
        }
    }
    Ok(Value::Null)
}

/// What the panel offers for "test ..."
pub fn names() -> impl Iterator<Item = (&'static str, &'static str)> {
    TESTS.iter().map(|(id, name, ..)| (*id, *name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_click_on_a_mark_takes_it_away() {
        let mut marks = Vec::new();
        toggle_mark(&mut marks, Mark { screen: 0, x: 100, y: 100 }, 12.0);
        toggle_mark(&mut marks, Mark { screen: 1, x: 100, y: 100 }, 12.0);
        toggle_mark(&mut marks, Mark { screen: 0, x: 105, y: 96 }, 12.0);
        assert!(marks.len() == 1 && marks[0].screen == 1);
    }

    #[test]
    fn layers_help_and_marks_have_numbers_of_their_own() {
        // six monitors, two layers each
        assert!(LAYERS + 12 <= HELP && HELP < MARKS && MARKS + MARKS_MAX as u32 <= glass::LENS);
    }
}
