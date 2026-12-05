//! Black hole, the gargantua view (src/wallpapers/blackhole.js): a ray-traced
//! black hole in coloured characters. Every character cell is a ray of light
//! traced backwards from the viewer past a Schwarzschild black hole, with the
//! photon orbit equation  d²u/dφ² = 3Mu² − u  (u = 1/r, M = 1). A ray falls
//! through the horizon (the shadow), lands on the thin disk of gas, or escapes
//! to the stars. Nothing is drawn by hand: the far side of the disk bent up
//! over the top, the photon ring hugging the shadow and the stretched stars
//! all come out of the tracing, which runs once per screen size.
//!
//! Reactions: a message is a clump of gas in the app's colour spiralling in
//! from the outer edge; when it falls in, the photon ring flares in its colour
//! and fades over the afterglow. Each waiting app is a hot spot orbiting in the
//! disk in its colour; rest the cursor on it to mark it seen, and it fades
//! where it is. A flash lights the ring and the disk.

use super::night::{Flags, Grid};
use super::radar::DEFAULT_FONT;
use super::techy::{Rgb, mixc, rgb64, scale};
use super::{Device, Look, Opts, Out, Painter, Target};
use crate::cpu::Frame;
use crate::gpu::Gpu;
use crate::noise::{hash, sstep};

type V3 = [f64; 3];
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm(a: V3) -> V3 {
    mul(a, 1.0 / (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt())
}

/// palettes.js BLACKHOLE: the gas by temperature, cold (outer edge) to hot, and the stars
pub fn palette(tint: &str) -> ([Rgb; 5], Rgb) {
    match tint {
        "natural" => ([[0.3, 0.08, 0.45], [0.75, 0.25, 0.75], [1.0, 0.55, 0.75], [1.0, 0.88, 0.9], [0.8, 0.95, 1.0]], [0.75, 0.8, 1.0]),
        "cool" => ([[0.05, 0.1, 0.4], [0.15, 0.35, 0.9], [0.4, 0.7, 1.0], [0.85, 0.95, 1.0], [1.0, 1.0, 1.0]], [0.8, 0.85, 1.0]),
        "green" => ([[0.02, 0.2, 0.1], [0.1, 0.6, 0.35], [0.2, 1.0, 0.6], [0.7, 1.0, 0.85], [1.0, 1.0, 1.0]], [0.5, 0.85, 0.65]),
        // after a long-exposure picture: a red outer edge, blue, white-hot inside
        "spectrum" => ([[0.55, 0.05, 0.03], [1.0, 0.24, 0.1], [0.22, 0.35, 0.9], [0.65, 0.78, 1.0], [1.0, 1.0, 1.0]], [0.8, 0.85, 1.0]),
        _ => ([[0.45, 0.05, 0.02], [0.95, 0.32, 0.06], [1.0, 0.72, 0.35], [1.0, 0.95, 0.85], [0.8, 0.9, 1.0]], [0.75, 0.82, 1.0]),
    }
}

// the view: elevation above the disk (degrees), the shadow's radius as a share
// of the screen height, the disk's outer edge (M), spiral arms
const ELEV: f64 = 5.0;
const SIZE: f64 = 0.17;
const R_OUT: f64 = 20.0;
const ARMS: f64 = 2.5;
const D: f64 = 60.0; // camera distance (M)
const R_IN: f64 = 6.0; // the disk's inner edge: the innermost stable orbit
const RAMP: usize = 12; // ".:-;=+*ox%#@", by ink, light to heavy

/// The disk's brightness by radius (thin-disk temperature profile)
fn profile(r: f64) -> f64 {
    (1.0 - (R_IN / r).sqrt()) / (r * r * r)
}

/// What a cell's ray meets
#[derive(Clone, Copy)]
enum Hit {
    Hole,
    /// the stars: where it ends up looking (longitude, latitude), how near it came to the photon sphere
    Sky { lon: f32, lat: f32, ring: f32 },
    Disk { r: f32, ang: f32, light: f32, temp: f32, kep: f32, swirl: f32 },
}

struct Camera {
    cam: V3,
    fwd: V3,
    right: V3,
    up: V3,
    e1: V3,
    peak: f64,
}
impl Camera {
    fn new() -> Camera {
        let e = ELEV.to_radians();
        let cam = [0.0, D * e.sin(), -D * e.cos()];
        let fwd = norm(mul(cam, -1.0));
        let right = norm([fwd[2], 0.0, -fwd[0]]);
        let up = [fwd[1] * right[2] - fwd[2] * right[1], fwd[2] * right[0] - fwd[0] * right[2], fwd[0] * right[1] - fwd[1] * right[0]];
        Camera { cam, fwd, right, up, e1: norm(cam), peak: profile(49.0 / 36.0 * R_IN) }
    }

    /// One ray through image-plane offset (a, b), in M
    fn trace(&self, a: f64, b: f64) -> Hit {
        let sky = |dir: V3, ring: f64| Hit::Sky { lon: dir[0].atan2(dir[2]) as f32, lat: dir[1].clamp(-1.0, 1.0).asin() as f32, ring: ring as f32 };
        let dir = norm(add(self.fwd, add(mul(self.right, a / D), mul(self.up, b / D))));
        let impact = a.hypot(b);
        if impact > 45.0 {
            // far out light barely bends (4M/b): skip the integration
            let bend = 4.0 / impact;
            return sky(norm(add(dir, add(mul(self.right, (-a / impact) * bend), mul(self.up, (-b / impact) * bend)))), 0.0);
        }
        // the ray stays in the plane through the hole spanned by e1 and e2
        let e1 = self.e1;
        let along = dot(dir, e1);
        let perp = add(dir, mul(e1, -along));
        let side = (perp[0] * perp[0] + perp[1] * perp[1] + perp[2] * perp[2]).sqrt().max(1e-9);
        let e2 = mul(perp, 1.0 / side);
        let u0 = 1.0 / D;
        let (mut u, mut w, mut phi, mut prev_y, mut umax) = (u0, -u0 * along / side, 0.0f64, self.cam[1], 0.0f64);
        let acc = |u: f64| 3.0 * u * u - u;
        for _ in 0..5000 {
            let h = if u < 0.05 { 0.02 } else { 0.005 }; // fine steps near the hole
            // (Runge-Kutta, fourth order)
            let (k1u, k1w) = (w, acc(u));
            let (k2u, k2w) = (w + h / 2.0 * k1w, acc(u + h / 2.0 * k1u));
            let (k3u, k3w) = (w + h / 2.0 * k2w, acc(u + h / 2.0 * k2u));
            let (k4u, k4w) = (w + h * k3w, acc(u + h * k3u));
            u += h / 6.0 * (k1u + 2.0 * k2u + 2.0 * k3u + k4u);
            w += h / 6.0 * (k1w + 2.0 * k2w + 2.0 * k3w + k4w);
            phi += h;
            umax = umax.max(u);
            if u >= 0.5 {
                return Hit::Hole; // inside r = 2M
            }
            let (c, s) = (phi.cos(), phi.sin());
            let er = add(mul(e1, c), mul(e2, s));
            let ephi = add(mul(e1, -s), mul(e2, c));
            if u <= 0.0 || (u < u0 && w < 0.0) {
                // escaped; the closer it came to the photon sphere (r = 3M), the brighter the ring
                let ring = (-(1.0 / umax - 3.0).max(0.0) / 0.22).exp();
                let uu = if u * u == 0.0 { 1e-9 } else { u * u };
                return sky(norm(add(mul(er, -w / uu), mul(ephi, 1.0 / u.max(1e-9)))), ring);
            }
            let r = 1.0 / u;
            let y = r * er[1];
            if (y > 0.0) != (prev_y > 0.0) && (R_IN..=R_OUT).contains(&r) {
                // landed on the disk. Doppler: gas orbits at v = sqrt(M/r); light
                // from gas coming towards us is bluer and brighter
                let p = mul(er, r);
                let travel = norm(add(mul(er, -w / (u * u)), mul(ephi, r)));
                let vel = [-p[2] / r, 0.0, p[0] / r];
                let (beta, towards) = ((1.0 / r).sqrt(), -dot(vel, travel));
                let g = (1.0 - 3.0 / r).sqrt() / (1.0 - beta * towards);
                let ang = p[2].atan2(p[0]);
                return Hit::Disk {
                    r: r as f32,
                    ang: ang as f32,
                    light: (((profile(r) / self.peak).powf(0.5) * g.powf(1.7)).min(3.0) * 1.5) as f32,
                    temp: (0.15 + 0.55 * (R_IN / r).powf(1.2) + 0.35 * (g - 1.0)) as f32,
                    kep: (R_IN / r).powf(1.5) as f32,
                    swirl: (ang + r.ln() * ARMS) as f32,
                };
            }
            prev_y = y;
        }
        Hit::Hole // circled too long near the photon sphere
    }
}

/// A seen app's hot spot fading where it is
struct Gone {
    colour: Rgb,
    r: f64,
    ang: f64,
    t0: f64,
}
/// This frame's hot spots
struct Spot {
    source: Option<String>,
    colour: Rgb,
    x: f64,
    z: f64,
    on: f64,
    /// the cells it shows in
    hits: Vec<usize>,
}

struct BlackHole {
    grid: Grid,
    heat: [Rgb; 5],
    star: Rgb,
    hits: Vec<Hit>,
    /// the cells' light this frame
    light: Vec<[f32; 3]>,
    star_cell: f64,
    still: bool,
    ready_at: Option<f64>,
    spin: f64,
    last_t: Option<f64>,
    /// where each place's hot spot is on its orbit (radians)
    orbits: [Option<f64>; 8],
    gone: Vec<Gone>,
    known: Vec<u64>,
}

pub fn gargantua(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    gargantua_on(Some(gpu), to, opts)
}
/// The same drawn on the CPU
pub fn gargantua_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(gargantua_on(None, to, opts))
}

fn gargantua_on(gpu: Device, to: Target, opts: &Opts) -> Box<dyn Painter> {
    let grid = Grid::new(gpu, to, "black hole", DEFAULT_FONT, ".:-;=+*ox%#@", Flags::default());
    let d = grid.dims();
    let (cols, rows) = (grid.cols, grid.rows);
    let aspect = (d.cw / d.ch) as f64;
    // the shadow's size: a share of the height, smaller on narrow screens
    let shadow_px = (d.h.min(d.w / 1.6)) as f64 * SIZE;
    let per_row = 3.0 * 3f64.sqrt() / shadow_px * d.ch as f64; // M per row
    let (cx, cy) = ((d.w * 0.5 / d.cw) as f64, (d.h * 0.5 / d.ch) as f64); // always centred
    // every cell's ray, once: the rows shared out over the processor's cores
    let camera = Camera::new();
    let mut hits = vec![Hit::Hole; cols * rows];
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let band = rows.div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        for (n, part) in hits.chunks_mut(band * cols).enumerate() {
            let camera = &camera;
            scope.spawn(move || {
                for (k, hit) in part.iter_mut().enumerate() {
                    let (x, y) = (k % cols, n * band + k / cols);
                    *hit = camera.trace((x as f64 - cx + 0.5) * aspect * per_row, -(y as f64 - cy + 0.5) * per_row);
                }
            });
        }
    });
    let (heat, star) = palette(opts.get("tint").map_or("fire", String::as_str));
    Box::new(BlackHole {
        grid,
        heat,
        star,
        hits,
        light: vec![[0.0; 3]; cols * rows],
        star_cell: per_row / D * 0.9,
        still: opts.contains_key("still"),
        ready_at: None,
        spin: 0.0,
        last_t: None,
        orbits: [None; 8],
        gone: Vec::new(),
        known: Vec::new(),
    })
}

/// A waiting app's orbit: its radius, by its place
fn orbit_r(i: usize) -> f64 {
    const SLOTS: [f64; 8] = [0.1, 0.45, 0.8, 0.28, 0.62, 0.95, 0.18, 0.52];
    R_IN + 2.2 + SLOTS[i % 8] * (R_OUT - R_IN - 4.0)
}

impl Painter for BlackHole {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        self.frame(&mut Out::Gpu(gpu, target), look)
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        self.frame(&mut Out::Cpu(frame), look)
    }
}

impl BlackHole {
    /// Work out this frame and draw it to `out`. Returns the waiting app under the cursor.
    fn frame(&mut self, out: &mut Out, look: &Look) -> Option<String> {
        let (t, now, apps) = (look.t, look.now, look.apps);
        let (cols, rows) = (self.grid.cols, self.grid.rows);
        let dt = self.last_t.map_or(0.0, |last| (t - last).clamp(0.0, 0.1));
        self.last_t = Some(t);
        self.spin += dt * 0.55;
        let flash = apps.flash(now) as f64;
        let ready = *self.ready_at.get_or_insert(now);
        let fade_in = if self.still { 1.0 } else { sstep(0.0, 1.2, now - ready) };
        let heat = self.heat;
        let heat_at = |x: f64| {
            let f = x.clamp(0.0, 1.0) * 4.0;
            let i = (f.floor() as usize).min(3);
            mixc(heat[i], heat[i + 1], f - i as f64)
        };

        // waiting apps: hot spots on fixed orbits, drifting round slowly (far
        // slower than the gas, so the cursor can rest on one)
        let mut spots: Vec<Spot> = Vec::new();
        for i in 0..8 {
            if !apps.waiting.iter().any(|w| w.i == i) && !apps.leaving.iter().any(|l| l.i == i) {
                self.orbits[i] = None;
            }
        }
        for w in apps.waiting.iter().filter(|w| w.i < 8) {
            let r = orbit_r(w.i);
            let an = self.orbits[w.i].unwrap_or(w.i as f64 * 2.4 + 1.0) - dt * 0.09 * (R_IN / r).powf(1.5);
            self.orbits[w.i] = Some(an);
            spots.push(Spot { source: Some(w.source.clone()), colour: rgb64(w.colour), x: r * an.cos(), z: r * an.sin(), on: apps.lit(w, now) as f64, hits: Vec::new() });
        }
        // a seen one fades out where it is over 1.5 s
        for l in &apps.leaving {
            if !self.known.contains(&l.t0.to_bits()) && l.i < 8 {
                self.gone.push(Gone { colour: rgb64(l.colour), r: orbit_r(l.i), ang: self.orbits[l.i].unwrap_or(l.i as f64 * 2.4 + 1.0), t0: l.t0 });
            }
        }
        self.known = apps.leaving.iter().map(|l| l.t0.to_bits()).collect();
        self.gone.retain(|g| now - g.t0 < 1.5);
        for g in &self.gone {
            spots.push(Spot { source: None, colour: g.colour, x: g.r * g.ang.cos(), z: g.r * g.ang.sin(), on: 1.0 - sstep(0.0, 1.5, now - g.t0), hits: Vec::new() });
        }
        // gas falling in: messages from the outer edge (4 s); into the hole,
        // the ring flares in its colour, fading over the afterglow
        let (mut ring_col, mut ring_boost) = (heat_at(0.8), flash * 1.2);
        let mut live: Vec<(Rgb, f64, f64, f64)> = Vec::new(); // colour, x, z, how lit
        for m in &apps.messages {
            const DUR: f64 = 4.0;
            let colour = rgb64(m.colour);
            let age = now - m.t0;
            let k = (age / DUR).clamp(0.0, 1.0);
            let r = R_OUT - (R_OUT - R_IN) * k * k;
            let an = (m.t0 * 7.3) % 6.283 - age * 1.2 - k * 5.0;
            let on = if age < DUR { sstep(0.0, 0.6, age) } else { 0.0 };
            let glow = if age > DUR * 0.9 { sstep(DUR * 0.9, DUR, age) * (-(age - DUR).max(0.0) / (m.tau * 0.6)).exp() } else { 0.0 };
            if glow > 0.02 {
                ring_col = mixc(ring_col, colour, glow.clamp(0.0, 1.0));
            }
            ring_boost += glow;
            if on > 0.01 {
                live.push((colour, r * an.cos(), r * an.sin(), on));
            }
        }

        let drift = t * 0.004; // the sky turns slowly behind the hole
        for i in 0..self.hits.len() {
            self.light[i] = match self.hits[i] {
                Hit::Hole => [0.0; 3],
                Hit::Disk { r, ang, light, temp, kep, swirl } => {
                    let sw = swirl as f64 - self.spin * kep as f64;
                    let tex = 0.7 + 0.3 * (sw * 8.0).sin() * (sw * 3.0 + 1.7).sin();
                    let mut c = scale(heat_at(temp as f64 + flash * 0.15), light as f64 * tex * (1.0 + 0.6 * flash));
                    if !spots.is_empty() || !live.is_empty() {
                        let (px, pz) = (r as f64 * (ang as f64).cos(), r as f64 * (ang as f64).sin());
                        for s in &mut spots {
                            // its shape (for the hit test, whatever its brightness), then its light
                            let shape = (-((px - s.x).powi(2) + (pz - s.z).powi(2)) / 2.4).exp();
                            let k = shape * s.on;
                            if shape > 0.35 && s.on > 0.05 && s.source.is_some() {
                                s.hits.push(i);
                            }
                            if k > 0.01 {
                                c = mixc(c, scale(s.colour, 1.6), (k * 1.3).clamp(0.0, 1.0));
                            }
                        }
                        for &(colour, x, z, on) in &live {
                            let k = (-((px - x).powi(2) + (pz - z).powi(2)) / 2.6).exp() * on;
                            if k > 0.01 {
                                c = mixc(c, scale(colour, 1.9), (k * 1.3).clamp(0.0, 1.0));
                            }
                        }
                    }
                    c.map(|v| v as f32)
                }
                Hit::Sky { lon, lat, ring } => {
                    let mut c = [0.0; 3];
                    let (sx, sy) = (((lon as f64 + drift) / self.star_cell).floor() as i32, (lat as f64 / self.star_cell).floor() as i32);
                    let st = hash(sx, sy, 1);
                    if st < 0.007 {
                        c = scale(self.star, hash(sx, sy, 2) * (0.55 + 0.45 * (t * 1.3 + st * 5000.0).sin()) * 0.9 * (1.0 + flash));
                    }
                    let rb = ring as f64 * (0.9 + ring_boost * 2.2);
                    if rb > 0.02 {
                        c = [c[0] + ring_col[0] * rb, c[1] + ring_col[1] * rb, c[2] + ring_col[2] * rb];
                    }
                    c.map(|v| v as f32)
                }
            };
        }

        // into characters: a tight halo of specks round the light, then the glyph by brightness
        self.grid.clear();
        for i in 0..self.light.len() {
            let mut c = self.light[i].map(|v| v as f64);
            let mut m = c[0].max(c[1]).max(c[2]);
            if m < 0.08 {
                let (x, y) = (i % cols, i / cols);
                if x == 0 || y == 0 || x == cols - 1 || y == rows - 1 {
                    continue;
                }
                let near = [self.light[i - 1], self.light[i + 1], self.light[i - cols], self.light[i + cols]];
                let h = [0, 1, 2].map(|q| (near[0][q] + near[1][q] + near[2][q] + near[3][q]) as f64 * 0.09);
                let hm = h[0].max(h[1]).max(h[2]);
                if hm > 0.02 && hash(x as i32, y as i32, 7) < hm * 4.0 {
                    (c, m) = (h, hm);
                }
            }
            let top = c[0].max(c[1]).max(c[2]);
            m *= fade_in;
            if m < 0.05 {
                continue;
            }
            let tone = (m / (1.0 + m * 0.35)).clamp(0.0, 1.0);
            let slot = ((tone * RAMP as f64).floor() as usize + 1).min(RAMP);
            let s = (0.45 + 0.55 * tone) / top * fade_in;
            self.grid.put_slot(i, slot as u8, c[0] * s, c[1] * s, c[2] * s);
        }
        self.grid.draw_to(out, t as f32);

        // the hot spot the cursor is on: within two columns and a row of one of its cells
        let (x, y) = look.cursor?;
        let d = self.grid.dims();
        let (mx, my) = ((x / d.cw).floor() as i64, (y / d.ch).floor() as i64);
        spots.into_iter().find(|s| s.hits.iter().any(|&i| ((i % cols) as i64 - mx).abs() <= 2 && ((i / cols) as i64 - my).abs() <= 1)).and_then(|s| s.source)
    }
}
