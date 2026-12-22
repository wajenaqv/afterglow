//! The reactions every wallpaper shares (src/wallpapers/waiting.js): waiting
//! apps that keep their place while others come and go, messages that fade
//! over their afterglow, and the flash. Times are seconds since the walls opened.

/// What the app tells the wallpapers (signals.rs `Reaction`, as the web walls get it)
#[derive(Clone, Debug)]
pub enum Reaction {
    /// a new message: a pulse in the app's colour, fading over `afterglow` seconds
    Pulse { source: String, colour: [u8; 3], afterglow: f32 },
    Flash,
    /// the whole list of apps with something waiting, each with its colour
    Lanterns(Vec<(String, [u8; 3])>),
    /// how many things wait in all, over every app
    Count(u32),
    /// the user's "echo new messages" switch
    Echo(bool),
}

pub struct Waiting {
    pub source: String,
    /// its colour now: a little whiter at the top of an echo
    pub colour: [f32; 3],
    /// the app's own colour
    pub base: [f32; 3],
    /// its place: 0, 1, 2 ... kept while it waits
    pub i: usize,
    pub born: f64,
}

pub struct Message {
    pub source: String,
    pub colour: [f32; 3],
    pub t0: f64,
    pub tau: f64,
    /// the app's place if it is waiting, else 8 and up
    pub i: usize,
}

/// A waiting app that was just seen: it fades out where it was
pub struct Leaving {
    pub i: usize,
    pub colour: [f32; 3],
    pub t0: f64,
}

#[derive(Default)]
pub struct Apps {
    pub waiting: Vec<Waiting>,
    pub messages: Vec<Message>,
    pub leaving: Vec<Leaving>,
    /// how many things wait in all
    pub count: u32,
    flash_at: Option<f64>,
    spot: usize,
    /// echo (off unless the user turns it on): a waiting app's light swells again
    /// now and then, so its colour is noticed. Planned echoes: source, when, how strong
    echo_on: bool,
    echoes: Vec<(String, f64, f64)>,
    /// reduce motion is on: no echoes (light only, but still motion)
    pub quiet: bool,
}

/// An echo: brighter by this much at its top, and a quarter whiter
pub const ECHO_LIGHT: f32 = 0.6;
const ECHO_LEN: f64 = 1.6;
const ECHO_GAP: f64 = 0.4;
/// a new message: five echoes 4 s apart, each softer, starting 3 s after it; then the light is still
const ECHO_BURST: [f64; 5] = [1.0, 0.85, 0.7, 0.55, 0.4];
const ECHO_SETTLE: f64 = 3.0;
const ECHO_EVERY: f64 = 4.0;
/// back at the desktop: one each, this strong
const ECHO_LOOK: f64 = 0.8;

/// How long a seen app takes to fade out, seconds
pub const LEAVE: f64 = 1.2;

fn unit(c: [u8; 3]) -> [f32; 3] {
    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]
}

impl Apps {
    pub fn on(&mut self, reaction: Reaction, now: f64) {
        match reaction {
            Reaction::Echo(on) => self.echo_on = on,
            Reaction::Pulse { source, colour, afterglow } => {
                if self.waiting.iter().any(|w| w.source == source) {
                    self.echo_burst(&source, now);
                }
                let i = match self.waiting.iter().find(|w| w.source == source) {
                    Some(w) => w.i,
                    None => {
                        self.spot += 1;
                        8 + (self.spot - 1) % 5
                    }
                };
                self.messages.push(Message { source, colour: unit(colour), t0: now, tau: (afterglow as f64).max(2.0), i });
                if self.messages.len() > 4 {
                    self.messages.remove(0);
                }
            }
            Reaction::Flash => self.flash_at = Some(now),
            Reaction::Count(n) => self.count = n,
            Reaction::Lanterns(items) => {
                // the ones no longer in the list were seen: they fade out
                for w in &self.waiting {
                    if !items.iter().any(|(source, _)| *source == w.source) {
                        self.leaving.push(Leaving { i: w.i, colour: w.colour, t0: now });
                    }
                }
                let old = std::mem::take(&mut self.waiting);
                self.echoes.retain(|e| items.iter().any(|(source, _)| *source == e.0));
                let fresh: Vec<String> = items.iter().take(8).filter(|(source, _)| !old.iter().any(|w| w.source == *source)).map(|(source, _)| source.clone()).collect();
                for source in &fresh {
                    self.echo_burst(source, now);
                }
                // places already held by apps that stay
                let mut taken: Vec<usize> = old.iter().filter(|w| items.iter().any(|(s, _)| *s == w.source)).map(|w| w.i).collect();
                for (source, colour) in items.into_iter().take(8) {
                    let (i, born) = match old.iter().find(|w| w.source == source) {
                        Some(w) => (w.i, w.born),
                        None => {
                            let free = (0..).find(|i| !taken.contains(i)).unwrap();
                            taken.push(free);
                            (free, now)
                        }
                    };
                    self.waiting.push(Waiting { source, colour: unit(colour), base: unit(colour), i, born });
                }
            }
        }
    }

    /// Drop what has faded (each frame)
    pub fn tidy(&mut self, now: f64) {
        self.messages.retain(|m| now - m.t0 < m.tau * 3.0);
        self.leaving.retain(|l| now - l.t0 < LEAVE);
        self.echoes.retain(|e| e.1 + ECHO_LEN > now - 5.0);
        // a quarter of the way to white at the top of an echo
        for i in 0..self.waiting.len() {
            let e = self.echo(&self.waiting[i].source, now);
            let w = &mut self.waiting[i];
            w.colour = w.base.map(|v| v + (1.0 - v) * 0.25 * e);
        }
    }

    /// Plan one echo, moved later until it overlaps no other (only one light moves at a time)
    fn plan_echo(&mut self, source: &str, mut at: f64, k: f64) {
        let mut moved = true;
        while moved {
            moved = false;
            for e in &self.echoes {
                if at < e.1 + ECHO_LEN + ECHO_GAP && e.1 < at + ECHO_LEN + ECHO_GAP {
                    at = e.1 + ECHO_LEN + ECHO_GAP;
                    moved = true;
                }
            }
        }
        self.echoes.push((source.to_string(), at, k));
    }
    /// A new message: drop what was planned for the app, plan its burst
    fn echo_burst(&mut self, source: &str, now: f64) {
        self.echoes.retain(|e| e.0 != source || e.1 <= now);
        for (i, k) in ECHO_BURST.iter().enumerate() {
            self.plan_echo(source, now + ECHO_SETTLE + i as f64 * ECHO_EVERY, *k);
        }
    }
    /// Back at the desktop after a while hidden: each waiting app echoes once, oldest first (unless one is coming anyway)
    pub fn back(&mut self, now: f64) {
        let mut order: Vec<(f64, String)> = self.waiting.iter().map(|w| (w.born, w.source.clone())).collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, source) in order {
            if !self.echoes.iter().any(|e| e.0 == source && e.1 > now) {
                self.plan_echo(&source, now + 0.6, ECHO_LOOK);
            }
        }
    }
    /// How far into an echo a waiting app is, 0..1
    pub fn echo(&self, source: &str, now: f64) -> f32 {
        if !self.echo_on || self.quiet {
            return 0.0;
        }
        match self.echoes.iter().find(|e| e.0 == source && now >= e.1 && now < e.1 + ECHO_LEN) {
            Some(e) => (e.2 * (std::f64::consts::PI * (now - e.1) / ECHO_LEN).sin().powi(2)) as f32,
            None => 0.0,
        }
    }

    pub fn flash(&self, now: f64) -> f32 {
        match self.flash_at {
            Some(at) => (-(now - at).max(0.0) / 0.7).exp() as f32,
            None => 0.0,
        }
    }

    /// Seconds since the last flash (a long time if there was none)
    pub fn flash_age(&self, now: f64) -> f64 {
        self.flash_at.map_or(1e9, |at| now - at)
    }

    /// How far a waiting app has lit up, breathing slowly (and echoing, up to 1 + ECHO_LIGHT)
    pub fn lit(&self, w: &Waiting, now: f64) -> f32 {
        Self::lit_without_echo(w, now) * (1.0 + ECHO_LIGHT * self.echo(&w.source, now))
    }

    /// How far a waiting app has lit up, without echoes: for a wallpaper whose
    /// lights mean something else (magnet: a charge, so an echo would bend the field)
    pub fn lit_without_echo(w: &Waiting, now: f64) -> f32 {
        let s = now - w.born;
        let t = (s / 1.2).min(1.0);
        (t * t * (3.0 - 2.0 * t) * (0.86 + 0.14 * (s * std::f64::consts::TAU / 5.0).sin())) as f32
    }

    /// How much of a message is left
    pub fn glow(&self, m: &Message, now: f64) -> f32 {
        let s = now - m.t0;
        ((s / 0.5).min(1.0) * (-(s / m.tau).powf(1.5)).exp()) as f32
    }

    /// How much of a seen app is left (never below 0: some wallpapers square it)
    pub fn left(&self, l: &Leaving, now: f64) -> f32 {
        (1.0 - (now - l.t0) / LEAVE).max(0.0) as f32
    }
}

/// Tells a painter which messages it has not started a reaction for yet
#[derive(Default)]
pub struct Fresh {
    seen: Vec<u64>,
}
impl Fresh {
    /// The messages that arrived since the last call
    pub fn messages<'a>(&mut self, apps: &'a Apps) -> Vec<&'a Message> {
        // a message is known by its arrival time (two never share one)
        let new: Vec<&Message> = apps.messages.iter().filter(|m| !self.seen.contains(&m.t0.to_bits())).collect();
        self.seen = apps.messages.iter().map(|m| m.t0.to_bits()).collect();
        new
    }
}

/// How long the cursor rests on a waiting app before it counts as seen, seconds
pub const REST: f64 = 0.8;

/// The cursor resting on a waiting app: which one, since when. The walls'
/// thread feeds it every frame with the app under the cursor (what the
/// painters answer) and the time; tests feed it a simulated clock.
#[derive(Default)]
pub struct Rest {
    on: Option<(String, f64)>,
}

impl Rest {
    /// This frame's app under the cursor. Returns it once the cursor has stayed
    /// on it for `REST` seconds (then starts over).
    pub fn step(&mut self, over: Option<String>, now: f64) -> Option<String> {
        match (over, &self.on) {
            (Some(source), Some((old, since))) if source == *old => {
                if now - since >= REST {
                    self.on = None;
                    return Some(source);
                }
            }
            (Some(source), _) => self.on = Some((source, now)),
            (None, _) => self.on = None,
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GREEN: [u8; 3] = [37, 211, 102];
    const RED: [u8; 3] = [234, 67, 53];
    const PURPLE: [u8; 3] = [150, 80, 200];

    fn list(items: &[(&str, [u8; 3])]) -> Reaction {
        Reaction::Lanterns(items.iter().map(|(s, c)| (s.to_string(), *c)).collect())
    }
    fn place(apps: &Apps, source: &str) -> Option<usize> {
        apps.waiting.iter().find(|w| w.source == source).map(|w| w.i)
    }

    #[test]
    fn waiting_apps_keep_their_places_while_others_come_and_go() {
        let mut apps = Apps::default();
        apps.on(list(&[("whatsapp", GREEN), ("gmail", RED), ("slack", PURPLE)]), 0.0);
        assert_eq!([place(&apps, "whatsapp"), place(&apps, "gmail"), place(&apps, "slack")], [Some(0), Some(1), Some(2)]);
        // gmail is seen: the others stay put, and a newcomer takes the free place
        apps.on(list(&[("whatsapp", GREEN), ("slack", PURPLE)]), 5.0);
        assert_eq!([place(&apps, "whatsapp"), place(&apps, "slack")], [Some(0), Some(2)]);
        apps.on(list(&[("slack", PURPLE), ("discord", [88, 101, 242]), ("whatsapp", GREEN)]), 6.0);
        assert_eq!([place(&apps, "whatsapp"), place(&apps, "discord"), place(&apps, "slack")], [Some(0), Some(1), Some(2)]);
        // an app that stays keeps when it was born (its light doesn't start again)
        assert_eq!(apps.waiting.iter().find(|w| w.source == "whatsapp").unwrap().born, 0.0);
        assert_eq!(apps.waiting.iter().find(|w| w.source == "discord").unwrap().born, 6.0);
    }

    #[test]
    fn at_most_eight_wait() {
        let mut apps = Apps::default();
        let many: Vec<(String, [u8; 3])> = (0..12).map(|i| (format!("app{i}"), GREEN)).collect();
        apps.on(Reaction::Lanterns(many), 0.0);
        assert_eq!(apps.waiting.len(), 8);
        let mut places: Vec<usize> = apps.waiting.iter().map(|w| w.i).collect();
        places.sort();
        assert_eq!(places, (0..8).collect::<Vec<_>>());
    }

    #[test]
    fn a_seen_app_fades_out_where_it_was() {
        let mut apps = Apps::default();
        apps.on(list(&[("whatsapp", GREEN), ("gmail", RED)]), 0.0);
        apps.on(list(&[("whatsapp", GREEN)]), 3.0);
        assert_eq!(apps.leaving.len(), 1);
        let l = &apps.leaving[0];
        assert_eq!(l.i, 1);
        assert_eq!(l.colour, unit(RED));
        assert!((apps.left(l, 3.0) - 1.0).abs() < 1e-6);
        assert!((apps.left(l, 3.0 + LEAVE / 2.0) - 0.5).abs() < 1e-6);
        // gone once it has faded
        apps.tidy(3.0 + LEAVE * 0.9);
        assert_eq!(apps.leaving.len(), 1);
        // nothing left, even in a frame drawn before it's dropped
        assert_eq!(apps.left(&apps.leaving[0], 3.0 + LEAVE * 10.0), 0.0);
        apps.tidy(3.0 + LEAVE + 0.01);
        assert!(apps.leaving.is_empty());
    }

    #[test]
    fn a_waiting_app_lights_up_and_breathes() {
        let mut apps = Apps::default();
        apps.on(list(&[("whatsapp", GREEN)]), 10.0);
        let w = &apps.waiting[0];
        assert_eq!(apps.lit(w, 10.0), 0.0);
        assert!(apps.lit(w, 10.6) > 0.3 && apps.lit(w, 10.6) < 0.7);
        // lit, breathing between 0.72 and 1.0, never off
        for k in 0..100 {
            let v = apps.lit(w, 12.0 + k as f64 * 0.1);
            assert!((0.71..=1.001).contains(&v), "lit {v}");
        }
    }

    #[test]
    fn the_flash_fades_in_about_two_seconds() {
        let mut apps = Apps::default();
        assert_eq!(apps.flash(5.0), 0.0);
        assert!(apps.flash_age(5.0) > 1e8);
        apps.on(Reaction::Flash, 5.0);
        assert!((apps.flash(5.0) - 1.0).abs() < 1e-6);
        assert!(apps.flash(5.7) > 0.3 && apps.flash(5.7) < 0.4);
        assert!(apps.flash(7.5) < 0.03);
        assert!((apps.flash_age(6.25) - 1.25).abs() < 1e-9);
    }

    #[test]
    fn a_message_takes_its_apps_place_or_a_spot_of_its_own() {
        let mut apps = Apps::default();
        apps.on(list(&[("whatsapp", GREEN), ("gmail", RED)]), 0.0);
        apps.on(Reaction::Pulse { source: "gmail".into(), colour: RED, afterglow: 6.0 }, 1.0);
        apps.on(Reaction::Pulse { source: "discord".into(), colour: [88, 101, 242], afterglow: 6.0 }, 2.0);
        apps.on(Reaction::Pulse { source: "teams".into(), colour: [80, 90, 200], afterglow: 6.0 }, 3.0);
        assert_eq!(apps.messages.iter().map(|m| m.i).collect::<Vec<_>>(), [1, 8, 9]);
        // only the last four are kept
        for k in 0..4 {
            apps.on(Reaction::Pulse { source: format!("x{k}"), colour: GREEN, afterglow: 6.0 }, 4.0 + k as f64);
        }
        assert_eq!(apps.messages.len(), 4);
        assert_eq!(apps.messages[0].source, "x0");
        // spots for apps that don't wait go round five places
        assert!(apps.messages.iter().all(|m| (8..13).contains(&m.i)));
    }

    #[test]
    fn a_message_fades_over_its_afterglow() {
        let mut apps = Apps::default();
        apps.on(Reaction::Pulse { source: "gmail".into(), colour: RED, afterglow: 6.0 }, 10.0);
        let m = &apps.messages[0];
        assert_eq!(m.tau, 6.0);
        assert_eq!(apps.glow(m, 10.0), 0.0);
        let peak = apps.glow(m, 10.5);
        assert!(peak > 0.9, "rises in half a second: {peak}");
        // falls all the time after that
        let mut last = peak;
        for k in 1..30 {
            let g = apps.glow(m, 10.5 + k as f64 * 0.5);
            assert!(g <= last + 1e-6, "glow rose again at {k}");
            last = g;
        }
        assert!(apps.glow(m, 16.0) < 0.4, "about a third left after one afterglow");
        // dropped after three afterglows
        apps.tidy(10.0 + 17.9);
        assert_eq!(apps.messages.len(), 1);
        apps.tidy(10.0 + 18.1);
        assert!(apps.messages.is_empty());
        // a very short afterglow is two seconds at least
        apps.on(Reaction::Pulse { source: "gmail".into(), colour: RED, afterglow: 0.5 }, 30.0);
        assert_eq!(apps.messages[0].tau, 2.0);
    }

    #[test]
    fn fresh_hands_each_message_over_once() {
        let mut apps = Apps::default();
        let mut fresh = Fresh::default();
        apps.on(Reaction::Pulse { source: "gmail".into(), colour: RED, afterglow: 6.0 }, 1.0);
        assert_eq!(fresh.messages(&apps).len(), 1);
        assert_eq!(fresh.messages(&apps).len(), 0);
        apps.on(Reaction::Pulse { source: "slack".into(), colour: PURPLE, afterglow: 6.0 }, 2.0);
        let new = fresh.messages(&apps);
        assert_eq!(new.len(), 1);
        assert_eq!(new[0].source, "slack");
    }

    #[test]
    fn count_is_kept() {
        let mut apps = Apps::default();
        apps.on(Reaction::Count(14), 0.0);
        assert_eq!(apps.count, 14);
    }

    #[test]
    fn echo_is_off_unless_switched_on() {
        let mut apps = Apps::default();
        apps.on(list(&[("whatsapp", GREEN)]), 0.0);
        for k in 0..400 {
            assert_eq!(apps.echo("whatsapp", k as f64 * 0.1), 0.0);
        }
    }

    #[test]
    fn echo_swells_five_times_softer_each_time_one_light_at_a_time() {
        let mut apps = Apps::default();
        apps.on(Reaction::Echo(true), 0.0);
        apps.on(list(&[("whatsapp", GREEN), ("gmail", RED)]), 0.0);
        // each app's echoes (sampled every 20 ms): when each is at its top, and how strong
        let mut tops: Vec<(String, f64, f32)> = Vec::new();
        for source in ["whatsapp", "gmail"] {
            let mut was = 0.0f32;
            for k in 0..2000 {
                let now = k as f64 * 0.02;
                let e = apps.echo(source, now);
                if e > 0.0 && was == 0.0 {
                    tops.push((source.into(), now, e));
                } else if e > 0.0 {
                    let top = tops.last_mut().unwrap();
                    if e > top.2 {
                        (top.1, top.2) = (now, e);
                    }
                }
                was = e;
            }
        }
        let whatsapp: Vec<f32> = tops.iter().filter(|t| t.0 == "whatsapp").map(|t| t.2).collect();
        assert_eq!(whatsapp.len(), 5, "{tops:?}");
        assert!((whatsapp[0] - 1.0).abs() < 0.01);
        assert!(whatsapp.windows(2).all(|p| p[1] < p[0]));
        assert_eq!(tops.iter().filter(|t| t.0 == "gmail").count(), 5);
        // never two lights swelling at once
        for k in 0..2000 {
            let now = k as f64 * 0.02;
            assert!(apps.echo("whatsapp", now) == 0.0 || apps.echo("gmail", now) == 0.0, "both echo at {now}");
        }
        // a waiting app's colour turns a little whiter at the top of an echo
        let top = tops[0].1;
        apps.tidy(top);
        let w = apps.waiting.iter().find(|w| w.source == "whatsapp").unwrap();
        assert!(w.colour[0] > w.base[0] && w.colour[0] <= w.base[0] + (1.0 - w.base[0]) * 0.25 + 1e-6);
        assert!(apps.lit(w, top) > 1.0, "brighter than lit at the top of an echo");
        // a wallpaper that opts out (magnet) sees the light as it would be without echoes
        assert!(Apps::lit_without_echo(w, top) <= 1.0);
    }

    #[test]
    fn back_at_the_desktop_each_app_echoes_once_oldest_first() {
        let mut apps = Apps::default();
        apps.on(Reaction::Echo(true), 0.0);
        apps.on(list(&[("whatsapp", GREEN)]), 0.0);
        apps.on(list(&[("whatsapp", GREEN), ("gmail", RED)]), 1.0);
        // long after the bursts
        apps.tidy(100.0);
        apps.back(100.0);
        let first = |source: &str| (0..500).map(|k| 100.0 + k as f64 * 0.01).find(|&now| apps.echo(source, now) > 0.0);
        let (w, g) = (first("whatsapp").unwrap(), first("gmail").unwrap());
        assert!(w < g, "whatsapp waited longer: it echoes first ({w} {g})");
        assert!((w - 100.6).abs() < 0.02);
    }

    #[test]
    fn waiting_apps_carry_over_a_wallpaper_switch() {
        // the walls' thread keeps one Apps for every wallpaper: a new painter
        // reads the same waiting apps, places and birth times
        let mut apps = Apps::default();
        apps.on(list(&[("whatsapp", GREEN), ("gmail", RED)]), 2.0);
        apps.on(Reaction::Count(4), 2.0);
        let before: Vec<(String, usize, f64)> = apps.waiting.iter().map(|w| (w.source.clone(), w.i, w.born)).collect();
        // the switch itself (wall.rs Msg::Scene) only makes new painters; the
        // app sends the list again, which must change nothing
        apps.on(list(&[("whatsapp", GREEN), ("gmail", RED)]), 30.0);
        let after: Vec<(String, usize, f64)> = apps.waiting.iter().map(|w| (w.source.clone(), w.i, w.born)).collect();
        assert_eq!(before, after);
        assert!(apps.leaving.is_empty());
        assert_eq!(apps.count, 4);
    }

    #[test]
    fn resting_for_point_eight_seconds_marks_seen() {
        let mut rest = Rest::default();
        let mut seen = Vec::new();
        // 20 frames a second, on the app from 1 s
        for k in 0..60 {
            let now = k as f64 * 0.05;
            // once seen, the app leaves the list: the cursor is on nothing
            let over = (now >= 1.0 && seen.is_empty()).then(|| "gmail".to_string());
            if let Some(s) = rest.step(over, now) {
                seen.push((s, now));
            }
        }
        assert_eq!(seen.len(), 1, "{seen:?}");
        assert!((seen[0].1 - 1.8).abs() < 0.051, "seen at {}", seen[0].1);
    }

    #[test]
    fn moving_off_or_to_another_app_starts_the_rest_again() {
        let mut rest = Rest::default();
        assert_eq!(rest.step(Some("gmail".into()), 0.0), None);
        assert_eq!(rest.step(Some("gmail".into()), 0.7), None);
        assert_eq!(rest.step(None, 0.75), None);
        assert_eq!(rest.step(Some("gmail".into()), 0.8), None);
        assert_eq!(rest.step(Some("gmail".into()), 1.5), None);
        assert_eq!(rest.step(Some("slack".into()), 1.6), None);
        assert_eq!(rest.step(Some("slack".into()), 2.3), None);
        assert_eq!(rest.step(Some("slack".into()), 2.45), Some("slack".into()));
        // and once seen, it takes another full rest
        assert_eq!(rest.step(Some("slack".into()), 2.5), None);
        assert_eq!(rest.step(Some("slack".into()), 3.0), None);
    }
}
