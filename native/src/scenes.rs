//! The wallpapers. Each is a `Scene`: a name and how to make its `Painter` for
//! one monitor. A painter works out a frame (the numbers its shaders read, the
//! reactions, which waiting app the cursor is on) and draws it.

use crate::apps::Apps;
use crate::gpu::Gpu;
use std::collections::HashMap;

/// A wallpaper's options, as its web version takes them in the URL (tint, look ...)
pub type Opts = HashMap<String, String>;

mod attractor;
mod blackhole;
mod blackholetrails;
mod circuit;
mod clock;
mod clockfonts;
pub mod clockstyles;
pub mod clocktime;
mod crtclock;
mod glowclock;
mod sysfont;
mod circuitboard;
mod constellation;
mod currents;
mod glow;
mod impossible;
mod jellyfish;
mod magnet;
mod night;
mod paws;
mod points;
mod radar;
mod sakura;
mod sheen;
mod silicon;
mod silk;
mod sprites;
mod startrails;
mod strands;
mod techy;

/// What a painter is given each frame
pub struct Look<'a> {
    /// the scene's clock, seconds (starts at 20 like the web versions)
    pub t: f64,
    /// real seconds, the clock the reactions run on
    pub now: f64,
    pub apps: &'a Apps,
    /// the cursor on this monitor, CSS px from its top-left, when it is over the desktop
    pub cursor: Option<(f32, f32)>,
}

/// What a painter draws into: one monitor's picture
#[derive(Clone, Copy)]
pub struct Target {
    pub format: wgpu::TextureFormat,
    pub px_w: u32,
    pub px_h: u32,
    /// the monitor's display scale: characters keep their size in CSS px
    pub dpr: f32,
}

pub trait Painter {
    /// Work out this frame and draw it into `target`. Returns the waiting app under the cursor.
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String>;
    /// Which of its palette's hues it wears, when it picks one itself (the big
    /// jellyfish): the corner clock and the hover corners match it
    fn hue(&self) -> Option<usize> {
        None
    }
}

pub struct Scene {
    pub name: &'static str,
    /// the most frames a second it is worth drawing (the web version's own rate)
    pub fps: u32,
    pub make: fn(&Gpu, Target, &Opts) -> Box<dyn Painter>,
}

pub const ALL: &[Scene] = &[
    Scene { name: "jellyfish", fps: 30, make: jellyfish::jellyfish },
    Scene { name: "big-jellyfish", fps: 30, make: jellyfish::big_jellyfish },
    Scene { name: "satin", fps: 20, make: sheen::satin },
    Scene { name: "marble", fps: 20, make: sheen::marble },
    Scene { name: "planet", fps: 20, make: sheen::planet },
    Scene { name: "ink", fps: 20, make: sheen::ink },
    Scene { name: "shimmer", fps: 20, make: glow::shimmer },
    Scene { name: "pond", fps: 20, make: glow::pond },
    Scene { name: "cloudsea", fps: 20, make: glow::cloudsea },
    Scene { name: "paws", fps: 15, make: paws::paws },
    Scene { name: "radar", fps: 20, make: radar::radar },
    Scene { name: "impossible", fps: 20, make: impossible::impossible },
    Scene { name: "silicon", fps: 20, make: silicon::stacked_chips },
    Scene { name: "silicon-processor", fps: 20, make: silicon::processor_chip },
    Scene { name: "silicon-dark", fps: 20, make: silicon::in_the_dark },
    Scene { name: "circuit", fps: 20, make: circuit::circuit },
    Scene { name: "currents", fps: 20, make: currents::currents },
    Scene { name: "magnet", fps: 20, make: magnet::magnet },
    Scene { name: "sakura", fps: 20, make: sakura::sakura },
    Scene { name: "constellation", fps: 15, make: constellation::constellation },
    Scene { name: "blackhole", fps: 20, make: black_hole },
    Scene { name: "startrails", fps: 20, make: startrails::startrails },
    Scene { name: "clock", fps: 30, make: clock::clock },
    Scene { name: "attractor", fps: 20, make: attractor::attractor },
    Scene { name: "silk", fps: 20, make: silk::silk },
    Scene { name: "drape", fps: 20, make: silk::drape },
];

pub fn by_name(name: &str) -> Option<&'static Scene> {
    ALL.iter().find(|s| s.name == name)
}

/// The black hole's views: trails (the default) and sweep are lines, gargantua is characters
fn black_hole(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    if opts.get("view").is_some_and(|v| v == "gargantua") { blackhole::gargantua(gpu, to, opts) } else { blackholetrails::trails(gpu, to, opts) }
}
