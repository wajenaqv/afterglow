//! Paws (src/wallpapers/paws.js): an invisible cat walking across the screen,
//! leaving glowing paw prints that fade. Walks come from seeds, so they are the
//! same cats as the web version's. A message is another cat in the app's
//! colour; rest the cursor and the walking cat comes over, circles it and sits.

use super::night::{self, Flags, Grid};
use super::{Device, Look, Opts, Out, Painter, Target};
use crate::apps::Fresh;
use crate::cpu::Frame;
use crate::gpu::{Dims, FontSize, Gpu, Layers};
use crate::noise::{Seeded, hash3};
use std::f64::consts::PI;

const STEP: f64 = 0.62; // seconds between prints
const LIFE: f64 = 11.0; // seconds a print takes to fade away
const PAUSE: f64 = 3.5; // seconds a cat stands still when it stops
const CURIOUS_AFTER: f64 = 1.2; // seconds the cursor must rest
const MAX_PRINTS: usize = 256;
const FLASH: [f64; 3] = [1.0, 240.0 / 255.0, 230.0 / 255.0];

type Rgb = [f64; 3];
fn c(r: u8, g: u8, b: u8) -> Rgb {
    [r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0]
}
fn smooth(a: f64, b: f64, v: f64) -> f64 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// palettes.js PAWS: one colour per walk, and what prints cool to as they fade
fn palette(opts: &Opts) -> (Vec<Rgb>, Rgb) {
    match opts.get("tint").map(String::as_str) {
        Some("cool") => (vec![c(140, 205, 255), c(120, 235, 240), c(150, 235, 210), c(170, 160, 255), c(110, 160, 255), c(190, 225, 255), c(100, 215, 200)], c(110, 120, 200)),
        Some("grey") => (vec![c(240, 242, 248), c(200, 205, 215), c(220, 220, 220), c(175, 180, 190), c(245, 240, 232)], c(110, 112, 120)),
        Some("warm") => (vec![c(255, 176, 150), c(255, 150, 190), c(255, 204, 128), c(255, 130, 130), c(255, 230, 150), c(255, 160, 90), c(255, 110, 160)], c(170, 90, 110)),
        _ => (
            vec![c(255, 176, 150), c(255, 150, 190), c(255, 204, 128), c(210, 175, 255), c(150, 235, 210), c(140, 205, 255), c(255, 130, 130), c(170, 160, 255), c(255, 230, 150), c(240, 150, 255), c(120, 235, 240)],
            c(175, 135, 205),
        ),
    }
}

#[derive(Clone, Copy)]
struct Print {
    x: f64,
    y: f64,
    /// its heading
    a: f64,
    /// when it lands (scene seconds)
    at: f64,
    /// the cat's own place then (between its feet) and its step number
    cx: f64,
    cy: f64,
    n: i32,
}

struct Walk {
    prints: Vec<Print>,
    end: f64,
    tint: Rgb,
}

struct Cat {
    walks: Vec<Walk>,
    n: i32,
}

/// How the prints get drawn
enum Draws {
    /// paws.wgsl, reading the glowing prints from a small texture
    Gpu(Layers, wgpu::Texture),
    /// the same light worked out in Rust (`light_cpu`), into a grid of characters
    Cpu(Grid),
}

struct Paws {
    draws: Draws,
    dims: Dims,
    tints: Vec<Rgb>,
    old: Rgb,
    /// the screen's width in heights, a print's size
    aspect: f64,
    u: f64,
    cats: [Cat; 2],
    /// walks started by messages
    messengers: Vec<Walk>,
    messenger_n: i32,
    fresh: Fresh,
    /// no new detour before this (scene seconds)
    curious_until: f64,
    /// where the cursor was last frame, and since when it has rested there
    cursor: Option<((f32, f32), f64)>,
    /// the cat visits a resting cursor (?fx=0: it doesn't)
    visits: bool,
    dice: Seeded,
}

pub fn paws(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    make(Some(gpu), to, opts)
}
pub fn paws_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(make(None, to, opts))
}
fn make(gpu: Device, to: Target, opts: &Opts) -> Box<dyn Painter> {
    // a finer character grid than the other scenes keeps the prints small but detailed
    let font = FontSize { rows: 165.0, min: 5.0, max: 10.0, line: 1.02 }.free_in_still(opts);
    let (draws, d) = match gpu {
        Some(gpu) => {
            let prints = crate::gpu::data_texture(gpu, MAX_PRINTS as u32, 2, wgpu::TextureFormat::Rgba32Float, &vec![0u8; MAX_PRINTS * 2 * 16]);
            let layers = night::lit(gpu, to, "paws", font, night::RAMP, Flags::default(), include_str!("paws.wgsl"), vec![prints.create_view(&Default::default())], &[(3, 1)]);
            let d = layers.dims;
            (Draws::Gpu(layers, prints), d)
        }
        None => {
            let grid = Grid::lit_cpu(to, "paws", font, night::RAMP, Flags::default());
            let d = grid.dims();
            (Draws::Cpu(grid), d)
        }
    };
    let (tints, old) = palette(opts);
    let size = opts.get("size").and_then(|s| s.parse::<f64>().ok()).unwrap_or(1.0).clamp(0.3, 2.5);
    Box::new(Paws {
        draws,
        dims: d,
        tints,
        old,
        aspect: (d.w / d.h) as f64,
        u: 0.06 * size,
        cats: [Cat { walks: Vec::new(), n: 0 }, Cat { walks: Vec::new(), n: 0 }],
        messengers: Vec::new(),
        messenger_n: 0,
        fresh: Fresh::default(),
        curious_until: -1e9,
        cursor: None,
        visits: opts.get("fx").is_none_or(|v| v != "0"),
        dice: Seeded::new(12345),
    })
}

impl Paws {
    /// A walk: in from a random point on any edge, heading for a point inside, wandering, out by another edge
    fn make_walk(&self, seed: i32, start: f64, tint: Option<Rgb>) -> Walk {
        let (a_w, u) = (self.aspect, self.u);
        let mut rnd = Seeded::new(seed);
        let (edge, e) = ((rnd.next() * 4.0).floor() as usize, rnd.next());
        let (mut x, mut y) = [(-0.08, e), (a_w + 0.08, e), (e * a_w, -0.08), (e * a_w, 1.08)][edge];
        let (tx, ty) = (a_w * (0.2 + rnd.next() * 0.6), 0.2 + rnd.next() * 0.6);
        let mut a = (ty - y).atan2(tx - x);
        let stride = u * 2.1; // short steps
        let off = u * 0.42; // feet almost in a single line
        let (wander, phase) = (0.04 + rnd.next() * 0.05, rnd.next() * 6.0);
        let stop_at = if rnd.next() < 0.45 { 6 + (rnd.next() * 8.0).floor() as i32 } else { -1 };
        let turn_at = 4 + (rnd.next() * 10.0).floor() as i32;
        let turn_by = if rnd.next() < 0.5 { -1.0 } else { 1.0 } * (0.5 + rnd.next() * 0.9);
        let picked = self.tints[(rnd.next() * self.tints.len() as f64).floor() as usize];
        let tint = tint.unwrap_or(picked); // a messenger cat walks in its app's colour
        let mut prints = Vec::new();
        let mut time = start;
        for n in 0..120 {
            a += wander * (n as f64 * 0.37 + phase).sin() + if n >= turn_at && n < turn_at + 5 { turn_by / 5.0 } else { 0.0 };
            x += a.cos() * stride;
            y += a.sin() * stride;
            let side = if n % 2 == 1 { 1.0 } else { -1.0 };
            prints.push(Print { x: x - a.sin() * off * side, y: y + a.cos() * off * side, a, at: time, cx: x, cy: y, n });
            time += STEP;
            if n == stop_at {
                // stops: the other foot comes up alongside, a print-width over, then a pause
                let across = u * 1.85 - off;
                prints.push(Print { x: x + a.sin() * across * side, y: y - a.cos() * across * side, a, at: time, cx: x, cy: y, n });
                time += STEP + PAUSE;
            }
            if n > 3 && (x < -0.12 || x > a_w + 0.12 || y < -0.12 || y > 1.12) {
                break;
            }
        }
        Walk { prints, end: time, tint }
    }

    /// The curious cat: the rest of a walk replaced by a detour towards (tx, ty),
    /// once round it, a sit beside it, then away. Returns when it ends.
    fn detour(&mut self, prints: &mut Vec<Print>, last: Print, tx: f64, ty: f64) -> f64 {
        let (a_w, u) = (self.aspect, self.u);
        let (mut x, mut y, mut a, mut n, mut time) = (last.cx, last.cy, last.a, last.n + 1, last.at + STEP);
        let (stride, off, r) = (u * 2.1, u * 0.42, u * 3.4); // a roomy circle, so the prints don't pile up
        let mut put = |px: f64, py: f64, pa: f64, side: Option<f64>, lat: f64, n: &mut i32, time: &mut f64| {
            let side = side.unwrap_or(if *n % 2 == 1 { 1.0 } else { -1.0 });
            prints.push(Print { x: px - pa.sin() * lat * side, y: py + pa.cos() * lat * side, a: pa, at: *time, cx: px, cy: py, n: *n });
            *n += 1;
            *time += STEP;
        };
        // 1. turn and walk towards it
        for _ in 0..60 {
            if (tx - x).hypot(ty - y) <= r + stride * 0.6 {
                break;
            }
            let want = (ty - y).atan2(tx - x);
            a += (want - a).sin().atan2((want - a).cos()).clamp(-0.38, 0.38);
            x += a.cos() * stride;
            y += a.sin() * stride;
            put(x, y, a, None, off, &mut n, &mut time);
        }
        // 2. once round it, the way it was already turning
        let t0 = (y - ty).atan2(x - tx);
        let dir = if (a - t0).sin() >= 0.0 { 1.0 } else { -1.0 };
        let steps = ((PI * 2.0 * r / stride).ceil() as i32).max(8);
        for k in 1..=steps {
            let th = t0 + dir * k as f64 * PI * 2.0 / steps as f64;
            x = tx + th.cos() * r;
            y = ty + th.sin() * r;
            a = th + dir * PI / 2.0;
            put(x, y, a, None, off, &mut n, &mut time);
        }
        // 3. sit beside it, facing it: the other foot comes alongside, then a pause
        a = (ty - y).atan2(tx - x);
        put(x, y, a, Some(-1.0), u * 0.92, &mut n, &mut time); // side by side, a print-width apart
        put(x, y, a, Some(1.0), u * 0.92, &mut n, &mut time);
        time += PAUSE + 1.0;
        // 4. wander off, away from it, until off screen
        a = (y - ty).atan2(x - tx) + (self.dice.next() - 0.5) * 1.2;
        for k in 0..90 {
            a += 0.05 * (k as f64 * 0.4).sin();
            x += a.cos() * stride;
            y += a.sin() * stride;
            put(x, y, a, None, off, &mut n, &mut time);
            if x < -0.12 || x > a_w + 0.12 || y < -0.12 || y > 1.12 {
                break;
            }
        }
        time
    }

    fn curious(&mut self, t: f64, tx: f64, ty: f64) {
        for ci in 0..2 {
            let Some(i) = self.cats[ci].walks.iter().position(|w| !w.prints.is_empty() && w.prints[0].at <= t && w.end > t) else { continue };
            let mut done: Vec<Print> = self.cats[ci].walks[i].prints.iter().copied().filter(|p| p.at <= t).collect();
            let Some(&last) = done.last() else { continue };
            if t - last.at > STEP * 1.5 {
                continue; // not mid-stride (standing still)
            }
            let end = self.detour(&mut done, last, tx, ty);
            let walk = &mut self.cats[ci].walks[i];
            walk.prints = done;
            walk.end = end;
            self.cats[ci].walks.truncate(i + 1); // later walks start again after the detour
            self.curious_until = end + 6.0;
            return;
        }
    }

    /// Two cats: the first walks again and again; the second only now and then
    fn walks_up_to(&mut self, t: f64) {
        for ci in 0..2 {
            while self.cats[ci].walks.last().is_none_or(|w| w.end < t + 1.0) {
                let n = self.cats[ci].n;
                let seed = 1000 + ci as i32 * 50021 + n * 7919;
                let r = hash3(n, ci as i32, 5) as f64;
                let gap = if ci == 0 { 1.5 + r * 2.5 } else { 20.0 + r * 35.0 };
                let start = match self.cats[ci].walks.last() {
                    Some(prev) => prev.end + gap,
                    None => [-LIFE * 0.5, 14.0][ci],
                };
                let walk = self.make_walk(seed, start, None);
                self.cats[ci].walks.push(walk);
                self.cats[ci].n += 1;
            }
            while self.cats[ci].walks.len() > 2 && self.cats[ci].walks[1].end + LIFE < t {
                self.cats[ci].walks.remove(0);
            }
        }
    }
}

impl Painter for Paws {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        self.frame(&mut Out::Gpu(gpu, target), look)
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        self.frame(&mut Out::Cpu(frame), look)
    }
}

impl Paws {
    /// Work out a frame and draw it wherever it goes
    fn frame(&mut self, out: &mut Out, look: &Look) -> Option<String> {
        let (t, d) = (look.t, self.dims);
        // the cursor resting a moment: the cat that's walking comes over
        self.cursor = match (look.cursor.filter(|_| self.visits), self.cursor) {
            (Some(now_at), Some((was, since))) if now_at == was => Some((was, since)),
            (Some(now_at), _) => Some((now_at, t)),
            (None, _) => None,
        };
        if let Some(((cx, cy), since)) = self.cursor {
            if t - since >= CURIOUS_AFTER && t >= self.curious_until {
                self.curious(t, (cx / d.h) as f64, (cy / d.h) as f64);
            }
        }
        self.walks_up_to(t);
        // a message: a messenger cat walks in from an edge, in the app's colour
        for m in self.fresh.messages(look.apps) {
            let colour = [m.colour[0] as f64, m.colour[1] as f64, m.colour[2] as f64];
            let walk = self.make_walk(90001 + self.messenger_n * 7919, t, Some(colour));
            self.messenger_n += 1;
            self.messengers.push(walk);
        }
        self.messengers.retain(|w| w.end + LIFE >= t);
        // a flash: every glowing print brightens for a moment
        let flash = (-look.apps.flash_age(look.now).max(0.0) / 0.5).exp();

        // the prints glowing now: row 0 x, y, cos, sin; row 1 colour, glow
        let mut data = vec![0f32; MAX_PRINTS * 2 * 4];
        let mut n = 0;
        for w in self.cats.iter().flat_map(|c| &c.walks).chain(&self.messengers) {
            for p in &w.prints {
                let age = t - p.at;
                if age < 0.0 || n >= MAX_PRINTS {
                    continue;
                }
                // lands with a soft flash, then fades slowly
                let g = smooth(0.0, 0.2, age) * (0.5 + 0.5 * (-age / 1.2).exp()) * (1.0 - smooth(LIFE * 0.3, LIFE, age));
                if g <= 0.01 {
                    continue;
                }
                // fresh prints run whiter, then take the walk's colour and cool to violet
                let fresh = (-age / 0.45).exp() * 0.5;
                let k = smooth(1.0, 7.0, age);
                let mut colour = [0.0; 3];
                for j in 0..3 {
                    colour[j] = (w.tint[j] + (self.old[j] - w.tint[j]) * k) * (1.0 - fresh) + FLASH[j] * fresh;
                    if flash > 0.01 {
                        colour[j] += FLASH[j] * flash * 0.6;
                    }
                }
                data[n * 4..n * 4 + 4].copy_from_slice(&[p.x as f32, p.y as f32, p.a.cos() as f32, p.a.sin() as f32]);
                let row1 = (MAX_PRINTS + n) * 4;
                data[row1..row1 + 4].copy_from_slice(&[colour[0] as f32, colour[1] as f32, colour[2] as f32, (g * (1.0 + flash)) as f32]);
                n += 1;
            }
        }
        match (&mut self.draws, out) {
            (Draws::Gpu(layers, prints), Out::Gpu(gpu, target)) => {
                gpu.queue.write_texture(
                    prints.as_image_copy(),
                    bytemuck::cast_slice(&data),
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(MAX_PRINTS as u32 * 16), rows_per_image: None },
                    wgpu::Extent3d { width: MAX_PRINTS as u32, height: 2, depth_or_array_layers: 1 },
                );
                let x = [[n as f32, self.u as f32, 0.0, 0.0], BACKGROUND];
                layers.draw(gpu, target, t as f32, 0.0, 0.0, &x);
            }
            (Draws::Cpu(grid), out) => {
                light_cpu(grid, &data, n, self.u as f32);
                grid.draw_to(out, t as f32);
            }
            _ => {}
        }
        None
    }
}

/// The scene's own faint background light
const BACKGROUND: [f32; 4] = [3.0 / 255.0, 3.0 / 255.0, 8.0 / 255.0, 0.0];

/// paws.wgsl `ellipseD`: about how far outside an ellipse (in its smaller radius's units)
fn ellipse_d(p: [f32; 2], c: [f32; 2], r: [f32; 2]) -> f32 {
    let (x, y) = ((p[0] - c[0]) / r[0], (p[1] - c[1]) / r[1]);
    ((x * x + y * y).sqrt() - 1.0) * r[0].min(r[1])
}

/// One bean's light: translucent, a little brighter towards its edge, with a soft halo
fn bean(d: f32) -> f32 {
    if d < 0.0 {
        return 0.62 + 0.38 * crate::noise::smooth(-0.09, 0.0, d);
    }
    0.32 * (-d / 0.07).exp()
}

/// paws.wgsl `printLight`: a print's light at `l` (in print sizes, along its heading)
fn print_light(l: [f32; 2]) -> f32 {
    let mut s = bean(ellipse_d(l, [0.62, -0.27], [0.25, 0.15])); // tall middle toes
    s += bean(ellipse_d(l, [0.62, 0.27], [0.25, 0.15]));
    s += bean(ellipse_d(l, [0.3, -0.64], [0.17, 0.155])); // smaller outer toes, lower
    s += bean(ellipse_d(l, [0.3, 0.64], [0.17, 0.155]));
    // the pad: a rounded triangle with a flat base
    let (dx, dy) = (l[0] + 0.06, l[1]);
    s += bean(ellipse_d(l, [-0.34, 0.0], [0.36, 0.52]).max(-(l[0] + 0.62)).min((dx * dx + dy * dy).sqrt() - 0.21));
    s
}

/// paws.wgsl `sampleCell` on the CPU, then each cell into a character. The
/// shader asks every print for every cell; here each print adds its light
/// only to the cells within its reach, in the same order (so the sums come
/// out the same). `data`: as for the texture, row 0 x, y, cos, sin of the
/// first `n` prints, row 1 their colour and glow; `u`: a print's size.
fn light_cpu(grid: &mut Grid, data: &[f32], n: usize, u: f32) {
    let d = grid.dims();
    let (cols, rows) = (grid.cols, grid.rows);
    // a cell in screen heights
    let (cw, ch) = (d.cw / d.h, d.ch / d.h);
    let mut light = vec![[BACKGROUND[0], BACKGROUND[1], BACKGROUND[2]]; cols * rows];
    let reach = u * 1.15;
    for i in 0..n {
        let a = &data[i * 4..i * 4 + 4];
        let b = &data[(MAX_PRINTS + i) * 4..(MAX_PRINTS + i) * 4 + 4];
        // the cells whose middles ((c + 0.5) cw) may be within reach
        let first_col = ((a[0] - reach) / cw - 0.5).ceil().max(0.0) as usize;
        let last_col = ((a[0] + reach) / cw - 0.5).floor().min(cols as f32 - 1.0);
        let first_row = ((a[1] - reach) / ch - 0.5).ceil().max(0.0) as usize;
        let last_row = ((a[1] + reach) / ch - 0.5).floor().min(rows as f32 - 1.0);
        if last_col < 0.0 || last_row < 0.0 {
            continue;
        }
        for r in first_row..=last_row as usize {
            for c in first_col..=last_col as usize {
                let (dx, dy) = ((c as f32 + 0.5) * cw - a[0], (r as f32 + 0.5) * ch - a[1]);
                if dx * dx + dy * dy > reach * reach {
                    continue;
                }
                let l = print_light([(dx * a[2] + dy * a[3]) / u, (-dx * a[3] + dy * a[2]) / u]);
                if l > 0.01 {
                    let p = &mut light[r * cols + c];
                    for j in 0..3 {
                        p[j] += b[j] * (1.25 * l * b[3]);
                    }
                }
            }
        }
    }
    grid.clear();
    for r in 0..rows {
        for c in 0..cols {
            if let Some((slot, rgb)) = night::lit_cell(light[r * cols + c], c as i32, r as i32) {
                grid.put_bytes(r * cols + c, slot, rgb);
            }
        }
    }
}
