//! Currents (src/wallpapers/currents.js): thousands of fine strands rooted on
//! a grid, combed by a slow invisible current. Each bends along the flow where
//! it stands, grows where the flow is fast and shrinks to nothing where it is
//! still, so ribbons of light swell and wander over the dark.
//!
//! Reactions: a message lets colour into the water, a patch in the app's colour
//! carried along by the current, spreading as it fades. Every app with something
//! waiting keeps a patch coloured, breathing slowly; rest the cursor on it to
//! mark it seen, and the current takes it away. A flash brightens every strand.

use super::strands::Strands;
use super::techy::{self, Rgb, rgb64};
use super::{Device, Look, Opts, Out, Painter, Target};
use crate::cpu::Frame;
use crate::apps::Fresh;
use crate::gpu::Gpu;
use crate::noise::{Seeded, sstep};

const fn c(r: u8, g: u8, b: u8) -> Rgb {
    [r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0]
}
// palettes.js CURRENTS: the hues the water runs through, a loop
const NATURAL: &[Rgb] = &[c(90, 215, 255), c(120, 120, 255), c(200, 110, 255), c(255, 95, 165), c(255, 160, 100), c(235, 110, 190), c(120, 130, 255)];
const COOL: &[Rgb] = &[c(80, 225, 220), c(60, 160, 255), c(95, 100, 255), c(150, 190, 255)];
const WARM: &[Rgb] = &[c(255, 205, 100), c(255, 130, 70), c(255, 85, 110), c(230, 80, 170), c(255, 120, 90)];
const GREY: &[Rgb] = &[c(240, 242, 248), c(150, 156, 170), c(205, 208, 215), c(120, 125, 138)];
const GREEN: &[Rgb] = &[c(51, 255, 153), c(125, 255, 192), c(30, 190, 115), c(170, 255, 215)];

const LEAN: f64 = 0.62; // the sideways part of the flow is held back, so few strands lie flat
const G: f64 = 0.04; // node spacing of the field's grid, screen heights

/// Gradient (Perlin) noise, about -1..1, on a table shuffled like the web version's
struct Noise {
    perm: [u8; 512],
}
impl Noise {
    fn new() -> Noise {
        let mut rnd = Seeded::new(4711);
        let mut p: Vec<u8> = (0..=255).collect();
        for i in (1..256).rev() {
            let j = (rnd.next() * (i as f64 + 1.0)).floor() as usize;
            p.swap(i, j);
        }
        let mut perm = [0; 512];
        for i in 0..512 {
            perm[i] = p[i & 255];
        }
        Noise { perm }
    }
    fn at(&self, x: f64, y: f64, z: f64) -> f64 {
        fn fade(t: f64) -> f64 {
            t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
        }
        fn lerp(a: f64, b: f64, t: f64) -> f64 {
            a + (b - a) * t
        }
        fn grad(h: u8, x: f64, y: f64, z: f64) -> f64 {
            let h = h & 15;
            let u = if h < 8 { x } else { y };
            let v = if h < 4 {
                y
            } else if h == 12 || h == 14 {
                x
            } else {
                z
            };
            (if h & 1 != 0 { -u } else { u }) + (if h & 2 != 0 { -v } else { v })
        }
        let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
        let (xi, yi, zi) = ((fx as i64 & 255) as usize, (fy as i64 & 255) as usize, (fz as i64 & 255) as usize);
        let (x, y, z) = (x - fx, y - fy, z - fz);
        let (u, v, w) = (fade(x), fade(y), fade(z));
        let p = |i: usize| self.perm[i & 511] as usize;
        let (a, b) = (p(xi) + yi, p(xi + 1) + yi);
        let (aa, ab, ba, bb) = (p(a) + zi, p(a + 1) + zi, p(b) + zi, p(b + 1) + zi);
        let (x1, y1, z1) = (x - 1.0, y - 1.0, z - 1.0);
        let q = |i: usize| self.perm[i & 255];
        lerp(
            lerp(lerp(grad(q(aa), x, y, z), grad(q(ba), x1, y, z), u), lerp(grad(q(ab), x, y1, z), grad(q(bb), x1, y1, z), u), v),
            lerp(lerp(grad(q(aa + 1), x, y, z1), grad(q(ba + 1), x1, y, z1), u), lerp(grad(q(ab + 1), x, y1, z1), grad(q(bb + 1), x1, y1, z1), u), v),
            w,
        )
    }
}

/// The current on a coarse grid (it is smooth), read between the nodes
struct Field {
    noise: Noise,
    /// a wide screen gets a wider ribbon
    wide: f64,
    /// where across the screen the ribbon runs
    mid: f64,
    /// scale of everything: smaller on a portrait screen
    s: f64,
    gw: usize,
    gh: usize,
    ps: Vec<f32>,
    vx: Vec<f32>,
    vy: Vec<f32>,
    hu: Vec<f32>,
    rb: Vec<f32>,
}
impl Field {
    /// How far to the right of the main ribbon's middle a point is: one wide
    /// ribbon always runs down the screen, its bends wandering
    fn beside(&self, x: f64, y: f64, t: f64) -> f64 {
        x - self.mid - self.wide * (0.2 * (y * 2.3 - t * 0.04).sin() + 0.1 * (y * 4.1 + t * 0.055 + 2.0).sin())
    }
    /// The stream function: a stream along the ribbon, with broad sweeps and
    /// faint eddies added, all carried slowly across the screen
    fn psi(&self, x: f64, y: f64, t: f64) -> f64 {
        let (dx, dy) = (x - 0.018 * t, y + 0.006 * t);
        0.48 * self.wide * (self.beside(x, y, t) / (0.34 * self.wide)).tanh() + 0.47 * self.noise.at(dx * 0.95, dy * 0.95, t * 0.045) + 0.1 * self.noise.at(dx * 2.2 + 31.0, dy * 2.2 + 7.0, t * 0.07 + 9.0)
    }
    fn set(&mut self, t: f64) {
        let (gw, gh, s) = (self.gw, self.gh, self.s);
        let pw = gw + 2; // one node more on every side, for the differences
        for j in 0..gh + 2 {
            for i in 0..pw {
                self.ps[j * pw + i] = (s * self.psi((i as f64 - 1.0) * G / s, (j as f64 - 1.0) * G / s, t)) as f32;
            }
        }
        for j in 0..gh {
            for i in 0..gw {
                let (k, n) = ((j + 1) * pw + i + 1, j * gw + i);
                self.vx[n] = (LEAN * (self.ps[k + pw] - self.ps[k - pw]) as f64 / (2.0 * G)) as f32;
                self.vy[n] = (-((self.ps[k + 1] - self.ps[k - 1]) as f64) / (2.0 * G)) as f32;
                let (x, y) = (i as f64 * G, j as f64 * G);
                // where in the palette: about two neighbouring hues at any moment, the pair moving slowly round the loop
                self.hu[n] = (0.0024 * t + 0.26 * self.noise.at(x * 0.7 + 50.0 - 0.01 * t, y * 0.7 + 20.0, t * 0.03 + 3.0)) as f32;
                // where the ribbons are: the rest of the screen stays black
                let off = self.beside(x / s, y / s, t) / (0.36 * self.wide);
                let ribbon = (-off * off).exp() + 0.8 * sstep(0.08, 0.35, self.noise.at((x - 0.02 * t) * 1.1 + 80.0, y * 1.1 + 60.0, t * 0.035 + 17.0));
                self.rb[n] = ribbon.min(1.0) as f32;
            }
        }
    }
    /// The flow at a point: its two parts, the hue, how much ribbon
    fn at(&self, x: f64, y: f64) -> [f64; 4] {
        let (gx, gy) = ((x / G).clamp(0.0, self.gw as f64 - 1.001), (y / G).clamp(0.0, self.gh as f64 - 1.001));
        let (i, j) = (gx.floor() as usize, gy.floor() as usize);
        let (u, v, n, gw) = (gx - i as f64, gy - j as f64, j * self.gw + i, self.gw);
        let (a, b, c, d) = ((1.0 - u) * (1.0 - v), u * (1.0 - v), (1.0 - u) * v, u * v);
        let read = |f: &[f32]| f[n] as f64 * a + f[n + 1] as f64 * b + f[n + gw] as f64 * c + f[n + gw + 1] as f64 * d;
        [read(&self.vx), read(&self.vy), read(&self.hu), read(&self.rb)]
    }
}
/// A patch of colour let into the water
struct Dye {
    x: f64,
    y: f64,
    colour: Rgb,
    t0: f64,
    tau: f64,
}

struct Currents {
    strands: Strands,
    field: Field,
    hues: &'static [Rgb],
    pace: f64,
    /// each strand's root: x, y, length factor, brightness factor
    roots: Vec<[f64; 4]>,
    dyes: Vec<Dye>,
    fresh: Fresh,
    /// the seen apps whose colour was already let go (by when they left)
    gone: Vec<u64>,
    last_t: Option<f64>,
}

pub fn currents(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    make(Some(gpu), to, opts)
}
pub fn currents_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(make(None, to, opts))
}
fn make(gpu: Device, to: Target, opts: &Opts) -> Box<dyn Painter> {
    let hues = match opts.get("tint").map(String::as_str) {
        Some("cool") => COOL,
        Some("warm") => WARM,
        Some("grey") => GREY,
        Some("green") => GREEN,
        _ => NATURAL,
    };
    let pace = match opts.get("flow").map(String::as_str) {
        Some("calm") => 0.55,
        Some("lively") => 1.8,
        _ => 1.0,
    };
    let a = to.px_w as f64 / to.px_h as f64;
    let s = if a < 1.0 { 0.62 } else { 1.0 };
    let (gw, gh) = ((a / G).ceil() as usize + 2, (1.0 / G).ceil() as usize + 2);
    let field = Field {
        noise: Noise::new(),
        wide: if a > 1.2 { 1.65 } else { 1.0 },
        mid: a * 0.57 / s, // in units of s, like the stream function
        s,
        gw,
        gh,
        ps: vec![0.0; (gw + 2) * (gh + 2)],
        vx: vec![0.0; gw * gh],
        vy: vec![0.0; gw * gh],
        hu: vec![0.0; gw * gh],
        rb: vec![0.0; gw * gh],
    };
    // a staggered grid, nudged a little: a plain one shows through as columns
    let mut rnd = Seeded::new(99);
    let (sx, sy) = (0.048 * s, 0.043 * s);
    let mut roots = Vec::new();
    let (mut j, mut y) = (0, -0.04);
    while y < 1.04 {
        let mut x = -0.06 + (j % 2) as f64 * sx * 0.5;
        while x < a + 0.06 {
            // (in this order: the web version draws its random numbers left to right)
            let rx = x + (rnd.next() - 0.5) * sx * 0.5;
            let ry = y + (rnd.next() - 0.5) * sy * 0.5;
            let len = 0.75 + 0.5 * rnd.next();
            let bright = 0.75 + 0.25 * rnd.next();
            roots.push([rx, ry, len, bright]);
            x += sx;
        }
        y += sy;
        j += 1;
    }
    // shuffled: the order decides who gets the room
    for i in (1..roots.len()).rev() {
        let j = (rnd.next() * (i as f64 + 1.0)).floor() as usize;
        roots.swap(i, j);
    }
    let strands = Strands::new(gpu, to, "currents", roots.len(), roots.len());
    Box::new(Currents { strands, field, hues, pace, roots, dyes: Vec::new(), fresh: Fresh::default(), gone: Vec::new(), last_t: None })
}

/// A waiting app's place: clear of the left fifth; the golden ratio keeps them apart
fn place(i: usize, aspect: f64) -> (f64, f64) {
    (aspect * (0.28 + 0.62 * ((i as f64 * 0.618 + 0.42) % 1.0)), 0.2 + 0.6 * ((i as f64 * 0.381 + 0.3) % 1.0))
}

impl Painter for Currents {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        self.frame(&mut Out::Gpu(gpu, target), look)
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        self.frame(&mut Out::Cpu(frame), look)
    }
}

impl Currents {
    /// Work out a frame and draw it wherever it goes
    fn frame(&mut self, out: &mut Out, look: &Look) -> Option<String> {
        let (t, real, aspect) = (look.t, look.now, self.strands.aspect);
        self.field.set(t * self.pace);
        let dt = self.last_t.map_or(0.0, |last| (t - last).clamp(0.0, 0.1));
        self.last_t = Some(t);

        // colour let into the water: a message, or a seen app's patch carried off
        for m in self.fresh.messages(look.apps) {
            let (x, y) = place(m.i, aspect);
            self.dyes.push(Dye { x, y, colour: rgb64(m.colour), t0: m.t0, tau: m.tau });
        }
        for l in &look.apps.leaving {
            if !self.gone.contains(&l.t0.to_bits()) {
                let (x, y) = place(l.i, aspect);
                self.dyes.push(Dye { x, y, colour: rgb64(l.colour), t0: l.t0, tau: 3.0 });
            }
        }
        self.gone = look.apps.leaving.iter().map(|l| l.t0.to_bits()).collect();
        while self.dyes.len() > 8 {
            self.dyes.remove(0);
        }
        self.dyes.retain(|d| real - d.t0 < d.tau * 3.0);
        for d in &mut self.dyes {
            let v = self.field.at(d.x, d.y);
            d.x += v[0] * 0.03 * dt;
            d.y += v[1] * 0.03 * dt;
        }
        let flash = 0.8 * look.apps.flash(real) as f64;
        // patches of colour: x, y, 1 / radius^2, strength, colour
        let mut patches: Vec<(f64, f64, f64, f64, Rgb)> = Vec::new();
        for l in &look.apps.waiting {
            let (x, y) = place(l.i, aspect);
            patches.push((x, y, 1.0 / (0.13 * 0.13), look.apps.lit(l, real) as f64, rgb64(l.colour)));
        }
        for d in &self.dyes {
            let s = real - d.t0;
            let rad = 0.12 + 0.16 * (1.0 - (-s / d.tau).exp());
            patches.push((d.x, d.y, 1.0 / (rad * rad), (s / 0.5).min(1.0) * (-(s / d.tau).powf(1.5)).exp(), d.colour));
        }

        self.strands.begin(dt);
        let (field, hues, s) = (&self.field, self.hues, self.field.s);
        for (id, root) in self.roots.iter().enumerate() {
            let (x, y) = (root[0], root[1]);
            let v = field.at(x, y);
            let sp = v[0].hypot(v[1]);
            let sin = v[1] / if sp == 0.0 { 1.0 } else { sp };
            // the desktop icons' fifth stays quiet
            let quiet = 0.22 + 0.78 * sstep(0.1 * aspect, 0.3 * aspect, x);
            let mut k = sstep(0.2, 1.0, sp) * v[3] * quiet;
            // the palette as a loop
            let n = hues.len();
            let f = (v[2] + 0.04 * sin).rem_euclid(1.0) * n as f64;
            let i = f.floor() as usize;
            let mut base = techy::mixc(hues[i % n], hues[(i + 1) % n], f - i as f64);
            // a patch: its own colour in the middle, the strands around it dimmed, so it stands out from any palette
            let (mut lit, mut dim) = (0.0f64, 1.0);
            for &(px, py, inv, strength, colour) in &patches {
                let d2 = ((x - px).powi(2) + (y - py).powi(2)) * inv;
                if d2 > 9.0 {
                    continue;
                }
                let w = (strength * 1.3).min(1.0) * (1.0 - sstep(0.65, 1.25, d2.sqrt()));
                dim *= 1.0 - 0.75 * strength * (-d2 / 3.0).exp() * (1.0 - w);
                lit = lit.max(w);
                base = techy::mixc(base, colour, w);
                k = k.max(0.95 * w); // it shows in still water too
            }
            k = (k * (1.0 + flash) + 0.15 * flash).min(1.5);
            if k < 0.03 || self.strands.sitting_out(id) {
                continue;
            }
            let len = 0.27 * s * k.min(1.2) * root[2];
            let light = (0.42 + 0.63 * k.min(1.0)) * root[3] * (1.0 + 0.5 * flash) * dim * (1.0 + 0.35 * lit);
            self.strands.add(id, x, y, len, light, base, (1.0 - 0.8 * lit) * k.min(1.0), |x, y| {
                let v = field.at(x, y);
                Some((v[0], v[1]))
            });
        }
        self.strands.end(out, t as f32);
        techy::over(look.cursor, self.strands.h, &look.apps.waiting, |l| place(l.i, aspect), 0.09).map(|l| l.source.clone())
    }
}
