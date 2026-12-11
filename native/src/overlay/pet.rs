//! DeskPet: a small ASCII pet in a corner of the desktop, over any wallpaper
//! (docs/deskpet.md). It is a living readout of job state (jobs.rs): typing
//! while work runs, looking up when a job needs you, celebrating when one
//! finishes, drooping when one fails, sleeping while quiet.
//!
//! A finished or failed job keeps its pet for a quarter of an hour, or until
//! the cursor rests on the pet (0.8 s, like a waiting app on a wallpaper):
//! then the app is told the job is seen. The pet is always there, or (show
//! on hover) only while the cursor is in its corner.
//!
//! Multiple jobs: the party grows. The chosen pet is always there and takes
//! the first job; each extra job brings a guest pet, capped, with a `+N`
//! badge beyond the cap. The bubble follows priority (needs-you, then
//! failed, done, working) and only ever shows job names and counts, never
//! content.
//!
//! Frames are pure ASCII in a fixed grid: fancy Unicode renders at different
//! widths and the grid wobbles. The whole party is one small picture made on
//! the CPU (`draw`), redrawn only when the frame or the jobs change, and laid
//! over the frame like the clock and the card — so the GPU and CPU renderers
//! show the same pet.

use super::draw::{Line, Rgb, Run, WHITE, mix};
use super::quads::Item;
use super::{PetCfg, Placed, Shared, Tools, View, ease, layout};
use serde_json::Value;

const EDGE_X: f32 = 36.0;
const EDGE_TOP: f32 = 30.0;
const EDGE_BOTTOM: f32 = 72.0; // clear of a taskbar
/// The most pets on show; more jobs than this become a `+N` badge
const CAP: usize = 4;
/// A finished job that ran at least this long earns a dance, not just a cheer
const DANCE_AFTER: u64 = 120;
/// How long a finished or failed job keeps its pet, unless the cursor rests
/// on the pet first
const STAYS: u64 = 15 * 60;
/// How long a finish moves (the dance, the cheer) before its pet holds its
/// pose: it may stand there for a quarter of an hour, and must stay calm
const CHEER: u64 = 6;
/// Rest the cursor on the pet this long and its finished and failed jobs
/// are seen (the same 0.8 s as a waiting app on a wallpaper)
const REST: f64 = 0.8;
/// Show on hover: the corner you rest in (CSS px), and how soon the pet
/// comes and goes, as for the corner clock
const ZONE: (f32, f32) = (220.0, 140.0);
const SHOW_AFTER: f64 = 0.5;
const HIDE_AFTER: f64 = 1.0;

const AMBER: Rgb = [255.0, 180.0, 50.0];
const GREEN: Rgb = [51.0, 255.0, 153.0];
const RED: Rgb = [255.0, 70.0, 60.0];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mood {
    Idle,
    Working,
    Needs,
    Done,
    Dance,
    Failed,
    Sleep,
}

impl Mood {
    /// Seconds a frame lasts
    fn tempo(self) -> f64 {
        match self {
            Mood::Dance => 0.26,
            Mood::Working => 0.38,
            Mood::Needs | Mood::Done => 0.65,
            _ => 0.9,
        }
    }
    fn colour(self, wall: Rgb) -> Rgb {
        match self {
            Mood::Needs => AMBER,
            Mood::Done | Mood::Dance => GREEN,
            Mood::Failed => RED,
            _ => wall,
        }
    }
}

/// One job as the app reports it (hover.rs HoverState `jobs`)
#[derive(Clone, PartialEq, Debug)]
struct Job {
    /// the app's id for it (jobs.rs), to say which job was seen
    id: String,
    name: String,
    /// running, needs, done or failed
    state: String,
    /// seconds in this state
    secs: u64,
    /// seconds it ran before finishing (done/failed), 0 while running
    ran: u64,
}

impl Job {
    fn mood(&self) -> Mood {
        match self.state.as_str() {
            "needs" => Mood::Needs,
            "failed" => Mood::Failed,
            "done" if self.secs < CHEER && self.ran >= DANCE_AFTER => Mood::Dance,
            "done" => Mood::Done,
            _ => Mood::Working,
        }
    }
    /// Done or failed: over, and waiting to be seen
    fn finished(&self) -> bool {
        self.state == "done" || self.state == "failed"
    }
    /// Has a pet in the party? Work in flight and a job asking for you
    /// always; a finished or failed one for a quarter of an hour, then its
    /// pet leaves (the app keeps such a job until its light is seen, up to
    /// 12 hours). It still counts as waiting.
    fn on_show(&self) -> bool {
        !self.finished() || self.secs < STAYS
    }
    /// Does its pet still move? A finished one only at first
    fn moves(&self) -> bool {
        !self.finished() || self.secs < CHEER
    }
}

/// The species, in guest order. The chosen pet leads; guests follow this
/// order, skipping the chosen one (fixed order for now: per-agent memory is
/// an open question in docs/deskpet.md).
const SPECIES: [&str; 5] = ["cat", "duck", "blob", "robot", "aftey"];

/// How strongly a pet's characters glow. Aftey is an orb of light: its
/// halo is real glow as much as characters.
fn glow_of(species: &str) -> f32 {
    if species == "aftey" { 0.85 } else { 0.35 }
}

fn party_order(main: &str) -> Vec<&'static str> {
    let main = if SPECIES.contains(&main) { main } else { "cat" };
    let mut order = vec![*SPECIES.iter().find(|s| **s == main).unwrap()];
    order.extend(SPECIES.iter().copied().filter(|s| *s != main));
    order
}

/// Frame sheets: a few lines of pure ASCII per frame, every line the same
/// width, and one height per species. Adding a species is one more arm here.
fn frames(species: &str, mood: Mood) -> &'static [&'static str] {
    match (species, mood) {
        ("duck", Mood::Idle) => &["   __    \n<(o )___ \n ( ._>  /\n  `----' ", "   __    \n<(- )___ \n ( ._>  /\n  `----' "],
        ("duck", Mood::Working) => &["   __         \n<(o )___      \n ( ._>  /[__] \n  `----'      ","   __         \n<(o )___      \n ( ._>  / [__]\n  `----'      "],
        ("duck", Mood::Needs) => &["   __  ? \n<(O )___ \n ( ._>  /\n  `----' ", "   __   ?\n<(O )___ \n ( ._>  /\n  `----' "],
        ("duck", Mood::Done) => &[" \\  __  /  \n  <(o )___ \n   ( ._>  /\n    `----' ", "  \\ __ /   \n  <(^ )___ \n   ( ._>  /\n    `----' "],
        ("duck", Mood::Dance) => &[
            " *  __      \n  <(o )___  \n \\ ( ._>  / \n    `----'  ",
            "    __  *   \n  <(^ )___  \n   ( ._>  /\\\n    `----'  ",
            " *  __      \n  <(o )___  \n   ( ._>  //\n    `----'  ",
            "    __      \n  <(^ )___ *\n \\ ( ._>  / \n    `----'  ",
        ],
        ("duck", Mood::Failed) => &["   __    \n<(x )___ \n ( ._.  \\\n  `----' "],
        ("duck", Mood::Sleep) => &["   __  z \n<(- )___z\n ( ._>  /\n  `----' ", "   __   z\n<(- )___ \n ( ._>  /\n  `----' "],
        ("blob", Mood::Idle) => &["  .---.  \n ( o o ) \n (  _  ) \n  `---'  ", "  .---.  \n ( - - ) \n (  _  ) \n  `---'  "],
        ("blob", Mood::Working) => &["  .---.      \n ( o o )     \n (  _  )[__] \n  `---'      ", "  .---.      \n ( o o )     \n (  _ )[__]  \n  `---'      "],
        ("blob", Mood::Needs) => &["  .---. ? \n ( O O )  \n (  o  )  \n  `---'   ", "  .---.  ?\n ( O O )  \n (  o  )  \n  `---'   "],
        ("blob", Mood::Done) => &[" \\.---./  \n  ( ^ ^ ) \n  (  v  ) \n   `---'  ", "  .---.   \n\\( ^ ^ )/ \n (  v  )  \n  `---'   "],
        ("blob", Mood::Dance) => &[
            " * .---.   \n  ( ^ ^ )  \n\\ (  v  ) /\n   `---'   ",
            "   .---. * \n  ( ^ ^ )  \n / (  v  )\\\n   `---'   ",
            "  .-----.  \n (  ^ ^  ) \n (   v   ) \n  `-----'  ",
            "   .---.   \n  ( ^ ^ ) *\n\\ (  v  )/ \n   `---'   ",
        ],
        ("blob", Mood::Failed) => &["  .---.  \n ( x x ) \n (  ~  ) \n  `---'  "],
        ("blob", Mood::Sleep) => &["  .---. z \n ( - - ) z\n (  _  )  \n  `---'   ", "  .---.  z\n ( - - )  \n (  _  )  \n  `---'   "],
        ("robot", Mood::Idle) => &["  [o_o]  \n  /|_|\\  \n   | |   \n  _| |_  ", "  [-_-]  \n  /|_|\\  \n   | |   \n  _| |_  "],
        ("robot", Mood::Working) => &["  [o_o]     \n  /|_|\\     \n   | | [__] \n  _| |_     ", "  [o_o]     \n  /|_|\\     \n   | |[__]  \n  _| |_     "],
        ("robot", Mood::Needs) => &["  [O_O] ? \n  /|_|\\   \n   | |    \n  _| |_   ", "  [O_O]  ?\n  /|_|\\   \n   | |    \n  _| |_   "],
        ("robot", Mood::Done) => &[" \\[o_o]/ \n   |_|   \n   | |   \n  _| |_  ", "  [^_^]  \n \\/|_|\\/ \n   | |   \n  _| |_  "],
        ("robot", Mood::Dance) => &[
            "\\ [o_o]  * \n   |_|     \n  / | \\    \n  _| |_    ",
            " * [o_o] / \n   |_|     \n  \\ | /    \n  _| |_    ",
            "  \\[o_o]/  \n   |_|     \n   | |     \n  _/ \\_    ",
            "  [^_^] *  \n \\/|_|\\/   \n   | |     \n  _| |_    ",
        ],
        ("robot", Mood::Failed) => &["  [x_x]  \n  /|_|\\  \n   | |   \n  _| |_  ", "  [x_x]  \n  \\|_|/  \n   | |   \n  _| |_  "],
        ("robot", Mood::Sleep) => &["  [-_-] z \n  /|_|\\ z \n   | |    \n  _| |_   ", "  [-_-]  z\n  /|_|\\   \n   | |    \n  _| |_   "],
        // aftey, a glowing orb, six rows tall where the others are four: its light breathes between
        // the specks inside it and the halo round it, its middle says how things are (a spinner while
        // working), it floats (the row under it is empty) and comes down to the ground to sleep or fail
        ("aftey", Mood::Idle) => &[
            "     .---.     \n   .' .:. `.   \n . | :(o): | . \n   `. ':' .'   \n     `---'     \n               ",
            " .   .---.   . \n   .'     `.   \n : |  (o)  | : \n   `.     .'   \n '   `---'   ' \n               ",
        ],
        ("aftey", Mood::Working) => &[
            "     .---.     \n   .'  .  `.   \n . |  (-)  | . \n   `.  '  .'   \n     `---'     \n               ",
            "     .---.     \n   .'  .  `.   \n . |  (\\)  | . \n   `.  '  .'   \n     `---'     \n               ",
            "     .---.     \n   .'  .  `.   \n . |  (|)  | . \n   `.  '  .'   \n     `---'     \n               ",
            "     .---.     \n   .'  .  `.   \n . |  (/)  | . \n   `.  '  .'   \n     `---'     \n               ",
        ],
        ("aftey", Mood::Needs) => &[
            " .   .---.   ? \n   .' .:. `.   \n : | :(!): | : \n   `. ':' .'   \n '   `---'   ' \n               ",
            "     .---.    ?\n   .'     `.   \n . |  (!)  | . \n   `.     .'   \n     `---'     \n               ",
        ],
        ("aftey", Mood::Done) => &[
            "  \\  .---.  /  \n   .'     `.   \n - |  (^)  | - \n   `.     .'   \n  /  `---'  \\  \n               ",
            " .   .---.   . \n   .' .:. `.   \n : | :(^): | : \n   `. ':' .'   \n '   `---'   ' \n               ",
        ],
        ("aftey", Mood::Dance) => &[
            " *   .---.     \n   .'     `.   \n \\ |  (^)  | / \n   `.     .'   \n     `---'     \n               ",
            "             * \n     .---.     \n   .'     `.   \n / |  (^)  | \\ \n   `.     .'   \n     `---'     ",
            "     .---.   * \n   .'     `.   \n / |  (^)  | \\ \n   `.     .'   \n     `---'     \n               ",
            " *             \n     .---.     \n   .'     `.   \n \\ |  (^)  | / \n   `.     .'   \n     `---'     ",
        ],
        ("aftey", Mood::Failed) => &[
            "               \n     .---.     \n   .'     `.   \n   |  (x)  |   \n   `.     .'   \n     `---'     ",
        ],
        ("aftey", Mood::Sleep) => &[
            "             z \n     .---.   z \n   .'     `.   \n   |  (-)  |   \n   `.     .'   \n     `---'     ",
            "              z\n     .---.     \n   .'     `.   \n   |  (-)  |   \n   `.     .'   \n     `---'     ",
        ],
        // the cat (and anything unknown): blush cheeks, > w <, ( u u ) paws
        (_, Mood::Working) => &["  /\\_/\\     \n (=o.o=)~   \n  > w <     \n ( u u )[__]", "  /\\_/\\     \n (=o.o=)~   \n  > w <     \n (uu  )[__] "],
        (_, Mood::Needs) => &["  /\\_/\\  ? \n (=O.O=)~  \n  > w <    \n ( u u )   ", "  /\\_/\\   ?\n (=O.O=)~  \n  > w <    \n ( u u )   "],
        (_, Mood::Done) => &["\\ /\\_/\\ /  \n (=^o^=)~  \n  > w <    \n ( u u )   ", " \\/\\_/\\/   \n (=^o^=)~  \n  > w <    \n ( u u )   "],
        (_, Mood::Dance) => &[
            "\\  /\\_/\\  * \n  (=^o^=)~  \n   > w <    \n  ( u  u )  ",
            " *  /\\_/\\ / \n   (=^o^=)~ \n    > w <   \n   (  u u)  ",
            "\\  /\\_/\\    \n  (=^o^=)~ *\n   > w <    \n  (u   u )  ",
            "   /\\_/\\  * \n  (=^o^=)~  \n   > w <    \n  ( u u )   ",
        ],
        (_, Mood::Failed) => &["  /\\_/\\    \n (=;.;=)~  \n  > ~ <    \n ( u u )   "],
        (_, Mood::Sleep) => &["  /\\_/\\  z \n (=-.-=)~ z\n  > w <    \n ( u u )   ", "  /\\_/\\   z\n (=-.-=)~  \n  > w <    \n ( u u )   "],
        _ => &["  /\\_/\\    \n (=o.o=)~  \n  > w <    \n ( u u )   ", "  /\\_/\\    \n (=-.-=)~  \n  > w <    \n ( u u )   "],
    }
}

/// What the bubble says: priority, not recency. Names and counts only.
fn bubble(jobs: &[Job], waiting: usize, quiet: bool) -> String {
    if quiet {
        return "quiet".into();
    }
    let names = |state: &str| jobs.iter().filter(|j| j.state == state).map(|j| j.name.as_str()).collect::<Vec<_>>();
    let needs = names("needs");
    if !needs.is_empty() {
        return format!("{} needs you", needs.join(" + "));
    }
    let failed = names("failed");
    if !failed.is_empty() {
        return format!("{} failed", failed.join(" + "));
    }
    let done = names("done");
    let working = names("running").len();
    if !done.is_empty() && working > 0 {
        return format!("{} finished. {working} still running", done.join(" + "));
    }
    if !done.is_empty() {
        return format!("{} finished", done.join(" + "));
    }
    if working > 1 {
        return format!("{working} jobs running");
    }
    if working == 1 {
        return format!("{} running", names("running")[0]);
    }
    if waiting > 0 {
        return format!("{waiting} waiting");
    }
    "all quiet".into()
}

/// What a frame did
#[derive(Default)]
pub struct Step {
    /// the picture changed
    pub changed: bool,
    /// the cursor rested on the pet: these jobs (their ids) are seen
    pub seen: Vec<String>,
}

/// One monitor's pet party
#[derive(Default)]
pub struct Pet {
    pic: Option<Placed>,
    /// where the picture sits (px), and its size
    at: (f32, f32),
    size: (f32, f32),
    /// what the picture was made for: redrawn only when this changes
    made: String,
    /// the animation's own time: it stands still while the monitor is paused
    clock: f64,
    /// how much of it shows (show on hover fades it in and out)
    a: f32,
    /// show on hover: the cursor is in the pet's corner, and since when it came or left
    hovered: bool,
    in_since: Option<f64>,
    out_since: Option<f64>,
    /// since when the cursor rests on a pet with something to dismiss
    rest_since: Option<f64>,
    /// jobs seen here, until the app's own list has dropped them
    gone: Vec<String>,
}

impl Pet {
    pub fn repaint(&mut self) {
        self.made.clear();
    }

    /// Showing, or about to (the cursor is in its corner)? Only then is the app asked about the jobs.
    pub fn live(&self) -> bool {
        self.a > 0.0 || self.hovered || self.in_since.is_some()
    }

    /// Is the cursor (CSS px) on the party's picture?
    fn under(&self, view: View, (x, y): (f32, f32)) -> bool {
        let (x, y, pad) = (x * view.d, y * view.d, 8.0 * view.d);
        self.pic.is_some() && x >= self.at.0 - pad && x < self.at.0 + self.size.0 + pad && y >= self.at.1 - pad && y < self.at.1 + self.size.1 + pad
    }

    /// Move along. `state` is the app's hover state (jobs, waiting, quiet).
    /// On a paused monitor (behind windows, or paused by you) the pet holds
    /// its pose, so the monitor is drawn again only when a job changes, not
    /// for every blink.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, t: &mut Tools, s: &Shared, view: View, state: Option<&Value>, cursor: Option<(f32, f32)>, paused: bool, now: f64, dt: f32, wall: [Rgb; 2]) -> Step {
        let cfg: &PetCfg = &s.pet;
        if !cfg.on {
            let had = self.pic.take().is_some();
            *self = Pet::default();
            return Step { changed: had, seen: Vec::new() };
        }
        // always there, or only while the cursor is in its corner (the corner clock's way)
        let always = cfg.show != "hover";
        if always {
            (self.hovered, self.in_since, self.out_since) = (false, None, None);
        } else {
            let inside = cursor.is_some_and(|at| layout::in_zone(view, &cfg.corner, ZONE, at) || self.under(view, at));
            if inside {
                self.out_since = None;
                if !self.hovered && now - *self.in_since.get_or_insert(now) >= SHOW_AFTER {
                    (self.hovered, self.in_since) = (true, None);
                }
            } else {
                self.in_since = None;
                if self.hovered && now - *self.out_since.get_or_insert(now) >= HIDE_AFTER {
                    (self.hovered, self.out_since) = (false, None);
                }
            }
        }
        let want = always || self.hovered;
        let mut step = Step { changed: ease(&mut self.a, if want { 1.0 } else { 0.0 }, dt, 0.6), seen: Vec::new() };
        if !want {
            self.rest_since = None;
            if self.a == 0.0 {
                self.pic = None; // costs nothing while hidden
                self.made.clear();
            }
            return step;
        }
        if !paused {
            self.clock = now;
        }

        let (jobs, waiting, quiet) = read_state(state);
        self.gone.retain(|id| jobs.iter().any(|j| &j.id == id));
        let mut jobs: Vec<Job> = jobs.into_iter().filter(|j| j.on_show() && !self.gone.contains(&j.id)).collect();
        // rest the cursor on the pet: its finished and failed jobs drain, then they are seen and their pets leave
        let mut drain = 0.0;
        let resting = self.a >= 0.9 && jobs.iter().any(Job::finished) && cursor.is_some_and(|at| self.under(view, at));
        if resting {
            drain = ((now - *self.rest_since.get_or_insert(now)) / REST).min(1.0) as f32;
            if drain >= 1.0 {
                step.seen = jobs.iter().filter(|j| j.finished()).map(|j| j.id.clone()).collect();
                self.gone.extend(step.seen.iter().cloned());
                jobs.retain(|j| !j.finished());
                (self.rest_since, drain) = (None, 0.0);
            }
        } else {
            self.rest_since = None;
        }

        // the party: one pet per job, the main pet alone when there are none
        let order = party_order(&cfg.pet);
        let shown = jobs.len().clamp(1, CAP);
        let extra = jobs.len().saturating_sub(CAP);
        // (species, mood, moving, draining)
        let mut party: Vec<(&str, Mood, bool, bool)> = Vec::new();
        for i in 0..shown {
            let (mood, moves, drains) = if quiet {
                (Mood::Sleep, true, false)
            } else if jobs.is_empty() {
                (Mood::Idle, true, false)
            } else {
                (jobs[i].mood(), jobs[i].moves(), jobs[i].finished())
            };
            party.push((order[i % order.len()], mood, moves, drains));
        }
        let say = bubble(&jobs, waiting, quiet);
        // each pet steps through its frames at its own tempo; one that has settled holds its first
        let steps: Vec<usize> = party.iter().map(|(_, m, moves, _)| if *moves { (self.clock / m.tempo()) as usize } else { 0 }).collect();
        let drained = (drain * 4.0) as u8;
        let key = format!("{}|{}|{}|{:?}|{:?}|{}|{}|{}", cfg.pet, cfg.corner, say, party, steps, extra, view.d, drained);
        if key == self.made && self.pic.is_some() {
            return step;
        }
        self.made = key;
        step.changed = true;

        let px = 15.0 * view.d;
        let line_h = 18.0 * view.d;
        let mut lines: Vec<Line> = Vec::new();
        // the bubble, then the pets side by side, then the ground they sit on
        let badge = if extra > 0 { format!("  +{extra}") } else { String::new() };
        lines.push(Line { px: 13.0 * view.d, h: line_h, gap: 2.0 * view.d, bold: false, runs: vec![Run::new(format!("({say}){badge}"), WHITE, 0.92)] });
        let rows: Vec<Vec<&str>> = party
            .iter()
            .zip(&steps)
            .map(|((species, mood, ..), step)| {
                let sheet = frames(species, *mood);
                sheet[step % sheet.len()].lines().collect()
            })
            .collect();
        // they stand on the same ground: a shorter pet has empty rows above it
        let tall = rows.iter().map(Vec::len).max().unwrap_or(0);
        for r in 0..tall {
            let mut runs = Vec::new();
            for (i, pet_rows) in rows.iter().enumerate() {
                if i > 0 {
                    runs.push(Run::new("  ", wall[0], 1.0));
                }
                let (species, mood, _, drains) = party[i];
                // under a resting cursor a finished pet's colour drains into the wallpaper's
                let colour = if drains { mix(mood.colour(wall[0]), wall[0], drained as f32 / 4.0) } else { mood.colour(wall[0]) };
                let above = tall - pet_rows.len();
                let text = if r >= above { pet_rows[r - above].to_string() } else { " ".repeat(pet_rows.first().map_or(0, |row| row.len())) };
                runs.push(Run::new(text, colour, 0.95).glow(colour, glow_of(species)));
            }
            lines.push(Line { px, h: line_h, gap: 0.0, bold: false, runs });
        }
        let ground: String = std::iter::repeat(". ").take(24).collect();
        lines.push(Line { px: 11.0 * view.d, h: 13.0 * view.d, gap: 0.0, bold: false, runs: vec![Run::new(ground, wall[1], 0.5)] });

        let written = t.ty.write(&lines, 6.0 * view.d, layout::sides(&cfg.corner).0);
        self.size = (written.w, written.h);
        self.pic = Some(Placed::new(t, written));
        self.at = layout::place(view, &cfg.corner, self.size.0, self.size.1, (EDGE_X, EDGE_TOP, EDGE_BOTTOM));
        step
    }

    pub fn items<'a>(&'a self, items: &mut Vec<Item<'a>>) {
        if let (Some(pic), true) = (&self.pic, self.a > 0.0) {
            items.push(pic.item(self.at.0, self.at.1, self.a));
        }
    }
}

/// The jobs, waiting count and quiet flag out of the app's hover state
fn read_state(state: Option<&Value>) -> (Vec<Job>, usize, bool) {
    let Some(state) = state else { return (Vec::new(), 0, false) };
    let jobs = state["jobs"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|j| {
                    Some(Job {
                        id: j["id"].as_str().unwrap_or("").to_string(),
                        name: j["name"].as_str()?.to_string(),
                        state: j["state"].as_str()?.to_string(),
                        secs: j["secs"].as_u64().unwrap_or(0),
                        ran: j["ran"].as_u64().unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    (jobs, state["waiting"].as_u64().unwrap_or(0) as usize, state["quiet"].as_bool().unwrap_or(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(name: &str, state: &str, secs: u64, ran: u64) -> Job {
        Job { id: name.into(), name: name.into(), state: state.into(), secs, ran }
    }

    #[test]
    fn every_frame_is_pure_ascii_in_a_fixed_grid() {
        for species in SPECIES {
            for mood in [Mood::Idle, Mood::Working, Mood::Needs, Mood::Done, Mood::Dance, Mood::Failed, Mood::Sleep] {
                let sheet = frames(species, mood);
                for frame in sheet {
                    assert!(frame.is_ascii(), "{species} {mood:?} has non-ASCII: {frame:?}");
                    let widths: Vec<usize> = frame.lines().map(|l| l.len()).collect();
                    let tall = if species == "aftey" { 6 } else { 4 };
                    assert_eq!(widths.len(), tall, "{species} {mood:?} is not {tall} rows");
                    assert!(widths.iter().all(|w| *w == widths[0]), "{species} {mood:?} rows differ: {widths:?}");
                }
                // and one width for every frame of a mood: in a right-hand
                // corner a wider frame would push the pet sideways as it moves
                let wide: Vec<usize> = sheet.iter().map(|f| f.lines().next().map_or(0, |l| l.len())).collect();
                assert!(wide.iter().all(|w| *w == wide[0]), "{species} {mood:?} frames differ in width: {wide:?}");
            }
        }
    }

    #[test]
    fn the_chosen_pet_leads_and_guests_follow() {
        assert_eq!(party_order("cat"), ["cat", "duck", "blob", "robot", "aftey"]);
        assert_eq!(party_order("duck"), ["duck", "cat", "blob", "robot", "aftey"]);
        assert_eq!(party_order("nonsense"), ["cat", "duck", "blob", "robot", "aftey"]);
        assert_eq!(party_order("aftey"), ["aftey", "cat", "duck", "blob", "robot"]);
    }

    #[test]
    fn the_bubble_follows_priority_not_recency() {
        let jobs = [job("build", "running", 9, 0), job("tests", "needs", 3, 0), job("deploy", "done", 1, 60)];
        assert_eq!(bubble(&jobs, 0, false), "tests needs you");
        let jobs = [job("build", "running", 9, 0), job("deploy", "done", 1, 60)];
        assert_eq!(bubble(&jobs, 0, false), "deploy finished. 1 still running");
        let jobs = [job("a", "needs", 3, 0), job("b", "needs", 2, 0)];
        assert_eq!(bubble(&jobs, 0, false), "a + b needs you");
        assert_eq!(bubble(&[], 3, false), "3 waiting");
        assert_eq!(bubble(&jobs, 0, true), "quiet");
    }

    #[test]
    fn a_long_finish_dances_and_a_short_one_cheers() {
        assert_eq!(job("build", "done", 1, 300).mood(), Mood::Dance);
        assert_eq!(job("build", "done", 1, 30).mood(), Mood::Done);
        // the dance is rationed: it settles after the cheer window
        assert_eq!(job("build", "done", CHEER, 300).mood(), Mood::Done);
        assert_eq!(job("build", "needs", 99, 0).mood(), Mood::Needs);
    }

    #[test]
    fn a_finished_or_failed_job_stays_a_quarter_of_an_hour() {
        // the app keeps a finished job until its light is seen, for hours
        for state in ["done", "failed"] {
            assert!(job("deploy", state, 0, 300).on_show());
            assert!(job("deploy", state, STAYS - 1, 300).on_show());
            assert!(!job("deploy", state, STAYS, 300).on_show());
            // it moves at first, then holds its pose
            assert!(job("deploy", state, CHEER - 1, 300).moves());
            assert!(!job("deploy", state, CHEER, 300).moves());
        }
        // work in flight and a job asking for you stay and move, however long
        for state in ["running", "needs"] {
            assert!(job("build", state, 7200, 0).on_show() && job("build", state, 7200, 0).moves());
        }
    }
}
