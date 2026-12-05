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
        if !self.echo_on {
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
        let s = now - w.born;
        let t = (s / 1.2).min(1.0);
        (t * t * (3.0 - 2.0 * t) * (0.86 + 0.14 * (s * std::f64::consts::TAU / 5.0).sin())) as f32 * (1.0 + ECHO_LIGHT * self.echo(&w.source, now))
    }

    /// How much of a message is left
    pub fn glow(&self, m: &Message, now: f64) -> f32 {
        let s = now - m.t0;
        ((s / 0.5).min(1.0) * (-(s / m.tau).powf(1.5)).exp()) as f32
    }

    /// How much of a seen app is left
    pub fn left(&self, l: &Leaving, now: f64) -> f32 {
        (1.0 - (now - l.t0) / LEAVE) as f32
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
