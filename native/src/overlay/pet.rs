//! DeskPet: a small ASCII pet in a corner of the desktop, over any wallpaper
//! (docs/deskpet.md). It is a living readout of job state (jobs.rs): typing
//! while work runs, looking up when a job needs you, celebrating when one
//! finishes, drooping when one fails, sleeping while quiet.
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

use super::draw::{Line, Rgb, Run, WHITE};
use super::quads::Item;
use super::{PetCfg, Placed, Shared, Tools, View, layout};
use serde_json::Value;

const EDGE_X: f32 = 36.0;
const EDGE_TOP: f32 = 30.0;
const EDGE_BOTTOM: f32 = 72.0; // clear of a taskbar
/// The most pets on show; more jobs than this become a `+N` badge
const CAP: usize = 4;
/// A finished job that ran at least this long earns a dance, not just a cheer
const DANCE_AFTER: u64 = 120;
/// How long a finish is celebrated before the pet settles
const CHEER: u64 = 6;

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
}

/// The species, in guest order. The chosen pet leads; guests follow this
/// order, skipping the chosen one (fixed order for now: per-agent memory is
/// an open question in docs/deskpet.md).
const SPECIES: [&str; 4] = ["cat", "duck", "blob", "robot"];

fn party_order(main: &str) -> Vec<&'static str> {
    let main = if SPECIES.contains(&main) { main } else { "cat" };
    let mut order = vec![*SPECIES.iter().find(|s| **s == main).unwrap()];
    order.extend(SPECIES.iter().copied().filter(|s| *s != main));
    order
}

/// Frame sheets: a few lines of pure ASCII per frame, every line the same
/// width. Adding a species is one more arm here.
fn frames(species: &str, mood: Mood) -> &'static [&'static str] {
    match (species, mood) {
        ("duck", Mood::Idle) => &["   __    \n<(o )___ \n ( ._>  /\n  `----' ", "   __    \n<(- )___ \n ( ._>  /\n  `----' "],
        ("duck", Mood::Working) => &["   __        \n<(o )___     \n ( ._>  /[__]\n  `----'     ", "   __         \n<(o )___      \n ( ._>  / [__]\n  `----'      "],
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

/// One monitor's pet party
#[derive(Default)]
pub struct Pet {
    pic: Option<Placed>,
    /// where the picture sits (px), and its size
    at: (f32, f32),
    /// what the picture was made for: redrawn only when this changes
    made: String,
}

impl Pet {
    pub fn repaint(&mut self) {
        self.made.clear();
    }

    /// Move along. `state` is the app's hover state (jobs, waiting, quiet).
    /// True when the picture changed.
    pub fn frame(&mut self, t: &mut Tools, s: &Shared, view: View, state: Option<&Value>, now: f64, wall: [Rgb; 2]) -> bool {
        let cfg: &PetCfg = &s.pet;
        if !cfg.on {
            let had = self.pic.take().is_some();
            self.made.clear();
            return had;
        }
        let (jobs, waiting, quiet) = read_state(state);
        // the party: one pet per job, the main pet alone when there are none
        let order = party_order(&cfg.pet);
        let shown = jobs.len().clamp(1, CAP);
        let extra = jobs.len().saturating_sub(CAP);
        let mut party: Vec<(&str, Mood)> = Vec::new();
        for i in 0..shown {
            let mood = if quiet {
                Mood::Sleep
            } else if jobs.is_empty() {
                Mood::Idle
            } else {
                jobs[i].mood()
            };
            party.push((order[i % order.len()], mood));
        }
        let say = bubble(&jobs, waiting, quiet);
        // each pet steps through its frames at its own tempo
        let steps: Vec<usize> = party.iter().map(|(_, m)| (now / m.tempo()) as usize).collect();
        let key = format!("{}|{}|{}|{:?}|{:?}|{}|{}", cfg.pet, cfg.corner, say, party, steps, extra, view.d);
        if key == self.made && self.pic.is_some() {
            return false;
        }
        self.made = key;

        let px = 15.0 * view.d;
        let line_h = 18.0 * view.d;
        let mut lines: Vec<Line> = Vec::new();
        // the bubble, then the pets side by side, then the ground they sit on
        let badge = if extra > 0 { format!("  +{extra}") } else { String::new() };
        lines.push(Line { px: 13.0 * view.d, h: line_h, gap: 2.0 * view.d, bold: false, runs: vec![Run::new(format!("({say}){badge}"), WHITE, 0.92)] });
        let rows: Vec<Vec<&str>> = party
            .iter()
            .zip(&steps)
            .map(|((species, mood), step)| {
                let sheet = frames(species, *mood);
                sheet[step % sheet.len()].lines().collect()
            })
            .collect();
        for r in 0..4 {
            let mut runs = Vec::new();
            for (i, pet_rows) in rows.iter().enumerate() {
                if i > 0 {
                    runs.push(Run::new("  ", wall[0], 1.0));
                }
                let colour = party[i].1.colour(wall[0]);
                runs.push(Run::new(pet_rows.get(r).copied().unwrap_or("").to_string(), colour, 0.95).glow(colour, 0.35));
            }
            lines.push(Line { px, h: line_h, gap: 0.0, bold: false, runs });
        }
        let ground: String = std::iter::repeat(". ").take(24).collect();
        lines.push(Line { px: 11.0 * view.d, h: 13.0 * view.d, gap: 0.0, bold: false, runs: vec![Run::new(ground, wall[1], 0.5)] });

        let written = t.ty.write(&lines, 6.0 * view.d, layout::sides(&cfg.corner).0);
        let (w, h) = (written.w, written.h);
        self.pic = Some(Placed::new(t, written));
        self.at = layout::place(view, &cfg.corner, w, h, (EDGE_X, EDGE_TOP, EDGE_BOTTOM));
        true
    }

    pub fn items<'a>(&'a self, items: &mut Vec<Item<'a>>) {
        if let Some(pic) = &self.pic {
            items.push(pic.item(self.at.0, self.at.1, 1.0));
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
        Job { name: name.into(), state: state.into(), secs, ran }
    }

    #[test]
    fn every_frame_is_pure_ascii_in_a_fixed_grid() {
        for species in SPECIES {
            for mood in [Mood::Idle, Mood::Working, Mood::Needs, Mood::Done, Mood::Dance, Mood::Failed, Mood::Sleep] {
                for frame in frames(species, mood) {
                    assert!(frame.is_ascii(), "{species} {mood:?} has non-ASCII: {frame:?}");
                    let widths: Vec<usize> = frame.lines().map(|l| l.len()).collect();
                    assert_eq!(widths.len(), 4, "{species} {mood:?} is not 4 rows");
                    assert!(widths.iter().all(|w| *w == widths[0]), "{species} {mood:?} rows differ: {widths:?}");
                }
            }
        }
    }

    #[test]
    fn the_chosen_pet_leads_and_guests_follow() {
        assert_eq!(party_order("cat"), ["cat", "duck", "blob", "robot"]);
        assert_eq!(party_order("duck"), ["duck", "cat", "blob", "robot"]);
        assert_eq!(party_order("nonsense"), ["cat", "duck", "blob", "robot"]);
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
}
