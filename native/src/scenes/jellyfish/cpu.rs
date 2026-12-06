//! The jellyfish on the CPU: jelly.wgsl's `vs_point` for every sample (where
//! it lands, how bright, what colour), its light added into its character
//! cell, then jellyglyph.wgsl: the glow (a 7 x 5 box blur of the light) and
//! a character per cell. In f32, as the shaders have it.

use super::super::night::Grid;
use std::f32::consts::PI;

const TH_MAX: f32 = 1.3;
const PUSH: f32 = 0.35;

/// One draw's numbers (jelly.wgsl `J`): what is the same for all, then one jelly
pub struct J {
    cam: [f32; 4],
    view: [f32; 4],
    grid: [f32; 4],
    deep: [f32; 4],
    snow: [f32; 4],
    steps: [f32; 4],
    c: [f32; 4],
    tilt: [f32; 4],
    a: [f32; 4],
    b: [f32; 4],
    bell: [f32; 4],
    glow: [f32; 4],
    tent: [f32; 4],
}

impl J {
    /// From a block of 52 numbers, in the shader's order
    pub fn new(x: &[f32]) -> J {
        let v = |k: usize| [x[k * 4], x[k * 4 + 1], x[k * 4 + 2], x[k * 4 + 3]];
        J { cam: v(0), view: v(1), grid: v(2), deep: v(3), snow: v(4), steps: v(5), c: v(6), tilt: v(7), a: v(8), b: v(9), bell: v(10), glow: v(11), tent: v(12) }
    }
    fn pulse(&self, tt: f32) -> f32 {
        let u = fract((tt + self.b[1]) / self.b[0]);
        if u < 0.3 {
            return ((u / 0.3) * (PI / 2.0)).sin();
        }
        let c = (((u - 0.3) / 0.7) * (PI / 2.0)).cos();
        c * c
    }
    fn p_at(&self, tt: f32) -> f32 {
        self.pulse(tt).max(0.75 * self.a[2])
    }
    fn push_of(&self, tt: f32) -> f32 {
        let c = (tt + self.b[1]) / self.b[0];
        let f = ((c - c.floor()) / 0.45).min(1.0);
        c.floor() + f * f * (3.0 - 2.0 * f)
    }
    fn drag(&self, lag: f32) -> f32 {
        PUSH * (self.b[2] - self.push_of(self.deep[3] - lag))
    }
}

/// WGSL's fract: what is left above the whole number below
fn fract(x: f32) -> f32 {
    x - x.floor()
}

/// Where a sample's light lands and how much: its cell, colour times weight, weight, tentacle weight
struct Hit {
    cell: usize,
    rgb: [f32; 3],
    w: f32,
    tent: f32,
}

/// jelly.wgsl `glow`: project, find the cell, weight by area and fog
fn glow(j: &J, p: [f32; 3], b: f32, col0: [f32; 3], is_tent: f32, area: f32) -> Option<Hit> {
    let mut col = col0;
    let x1 = p[0] * j.cam[0] - p[2] * j.cam[1];
    let z1 = p[0] * j.cam[1] + p[2] * j.cam[0];
    let y2 = p[1] * j.cam[2] - z1 * j.cam[3];
    let z2 = p[1] * j.cam[3] + z1 * j.cam[2] + j.view[2];
    if z2 < 1.0 {
        return None;
    }
    let focal = j.view[3];
    let c = ((j.view[0] / 2.0 + (x1 * focal) / z2) / j.grid[0]).floor();
    let r = ((j.view[1] / 2.0 - (y2 * focal) / z2) / j.grid[1]).floor();
    if c < 0.0 || r < 0.0 || c >= j.grid[2] || r >= j.grid[3] {
        return None;
    }
    let cell_area = ((j.grid[0] * z2) / focal) * ((j.grid[1] * z2) / focal);
    // seen through water: farther away is dimmer and bluer
    let fog = ((z2 - (j.view[2] - 4.0)) / 8.0).clamp(0.0, 1.0);
    if fog > 0.0 {
        for k in 0..3 {
            col[k] += (j.deep[k] - col[k]) * (fog * 0.45);
        }
    }
    let mut w = b;
    if area > 0.0 {
        w = (b * area) / cell_area;
    }
    w *= 1.0 - 0.45 * fog;
    Some(Hit { cell: r as usize * j.grid[2] as usize + c as usize, rgb: col.map(|v| v / 255.0 * w), w, tent: is_tent * w })
}

/// jelly.wgsl `vs_point`: one sample [p0, p1, p2, p3, kind]
fn sample(j: &J, s: &[f32]) -> Option<Hit> {
    let kind = (s[4] + 0.5) as i32;
    let t = j.deep[3];
    if kind == 3 {
        // marine snow, drifting slowly down
        let m = s[1] - t * (0.08 + s[3] * 0.06) + 10.0;
        let y = m - 20.0 * (m / 20.0).floor() - 10.0;
        return glow(j, [s[0] * j.snow[3] * 1.05 + (t * 0.2 + s[3] * 9.0).sin() * 0.3, y, s[2]], 0.06 + 0.1 * s[3], [j.snow[0], j.snow[1], j.snow[2]], 0.0, 0.0);
    }
    let (big_r, hb, p, flash, jr) = (j.tilt[2], j.tilt[3], j.a[0], j.a[1], j.a[3]);
    let rgb = |v: [f32; 4]| [v[0], v[1], v[2]];
    let (local, b, col, is_tent, area);
    if kind == 0 {
        // bell: ring th, sample i of the ring
        let (th, i) = (s[0], s[1]);
        let (sth, cth) = (th.sin(), th.cos());
        let ring = (sth * big_r * j.steps[1] + 0.5).floor().max(10.0);
        if i >= ring {
            return None;
        }
        let thf = th / TH_MAX;
        // the rim curls in as the bell contracts and flares out as it relaxes
        let edge = (th - 1.02).max(0.0);
        let flare = 1.0 + edge * (0.45 * (1.0 - p) - 0.5 * p);
        let ny = cth * (big_r / hb);
        let whiten = thf.powf(5.0) * 0.4;
        let rim = [0, 1, 2].map(|k| j.bell[k] + (255.0 - j.bell[k]) * whiten);
        let gr = (th - 0.5).abs();
        let ph = (i / ring) * PI * 2.0;
        let (cph, sph) = (ph.cos(), ph.sin());
        let scallop = 1.0 + 0.035 * (ph * 16.0).sin() * thf;
        local = [big_r * sth * cph * scallop * flare, hb * cth, big_r * sth * sph * scallop * flare];
        let (nx, nz) = (sth * cph, sth * sph);
        let nl = (nx * nx + ny * ny + nz * nz).sqrt();
        let facing = ((nx * j.cam[1] - nz * j.cam[0]) / nl).abs(); // how directly this bit of membrane faces us
        let mut bb = 0.02 + 0.22 * (1.0 - facing).max(0.0).powf(2.2); // translucent: faint, edges glow
        bb += 0.3 * thf.powf(8.0);
        if (ph * 4.0).sin().abs() < 0.07 && th > 0.25 {
            bb += 0.18; // eight radial canals
        }
        // four horseshoe gonads round the top, glowing through the bell
        let gq = (ph * 2.0).sin().abs();
        let gonad = if gr < 0.14 && gq > 0.6 { 1.0 - gr / 0.14 } else { 0.0 };
        bb += gonad * 0.7;
        b = bb * flash;
        col = if gonad > 0.2 { rgb(j.glow) } else { rim };
        is_tent = 0.0;
        area = j.steps[0] * big_r * ((PI * 2.0) / j.steps[1]);
    } else if kind == 1 {
        // oral arm a, s units down, u across
        let (a, sd, u, arm_len) = (s[0], s[1], s[2], s[3]);
        let ang = a * (PI / 2.0) + 0.4;
        let (ca, sa) = (ang.cos(), ang.sin());
        let sway = (sd * 1.6 - t * 1.1 + a).sin() * 0.15 * sd;
        let ruffle = (sd * 9.0 + u * 3.0 - t * 2.0).sin() * 0.08;
        let w = u * 0.12 * jr * (1.0 - sd / (1.2 * arm_len));
        local = [ca * (0.12 + sway) - sa * w + ruffle * ca, hb * 0.15 - sd - j.drag(sd * 0.08) * 0.6, sa * (0.12 + sway) + ca * w + ruffle * sa];
        b = 0.14 * flash * (1.0 - (sd / arm_len) * 0.6);
        col = [0, 1, 2].map(|k| j.glow[k] + (j.bell[k] - j.glow[k]) * 0.5);
        is_tent = 0.0;
        area = j.steps[2] * 0.07 * jr;
    } else {
        // tentacle i, s units down, len long
        let (i, sd, len) = (s[0], s[1], s[2]);
        let ph = (i / j.steps[3]) * PI * 2.0;
        let rx = big_r * TH_MAX.sin() * ph.cos();
        let rz = big_r * TH_MAX.sin() * ph.sin();
        let ry = hb * TH_MAX.cos();
        // waves travel down each tentacle, growing towards the tip
        let k = sd / len;
        let wave1 = (sd * 1.1 - t * 1.5 + i * 1.7).sin() * 0.35 * k;
        let wave2 = (sd * 0.8 - t * 1.1 + i).cos() * 0.25 * k;
        // lower down, it follows the bell's width and push from a moment ago
        let lag = sd * 0.11;
        let pl = j.p_at(t - lag);
        let follow = (1.0 - 0.18 * pl) / (1.0 - 0.18 * p);
        let spread = (1.0 + 0.05 * sd * (1.0 - pl)) * follow;
        local = [rx * spread + wave1, ry - sd - j.drag(lag) * 0.7, rz * spread + wave2];
        b = 1.1 * (1.0 - k * 0.85);
        col = rgb(j.tent);
        is_tent = 1.0;
        area = j.steps[2] * 0.05;
    }
    // local -> world: the jelly's small tilt
    let world = [j.c[0] + local[0] * j.tilt[0] - local[1] * j.tilt[1], j.c[1] + local[0] * j.tilt[1] + local[1] * j.tilt[0], j.c[2] + local[2]];
    glow(j, world, b * j.c[3], col, is_tent, area)
}

/// The light added up per cell: colour times weight and weight (`light`), and the tentacles' weight (`tent`)
pub struct Light {
    pub light: Vec<[f32; 4]>,
    pub tent: Vec<f32>,
}

impl Light {
    pub fn new(cells: usize) -> Light {
        Light { light: vec![[0.0; 4]; cells], tent: vec![0.0; cells] }
    }
    pub fn clear(&mut self) {
        self.light.fill([0.0; 4]);
        self.tent.fill(0.0);
    }
    /// Every sample of one draw (`samples`: 5 numbers each), its light added where it lands
    pub fn add(&mut self, j: &J, samples: &[f32]) {
        for s in samples.chunks_exact(5) {
            if let Some(h) = sample(j, s) {
                let p = &mut self.light[h.cell];
                p[0] += h.rgb[0];
                p[1] += h.rgb[1];
                p[2] += h.rgb[2];
                p[3] += h.w;
                self.tent[h.cell] += h.tent;
            }
        }
    }
}

/// jellyglyph.wgsl `hash21`
fn hash21(x: f32, y: f32) -> f32 {
    let (mut px, mut py) = (fract(x * 123.34), fract(y * 456.21));
    let d = px * (px + 45.32) + py * (py + 45.32);
    px += d;
    py += d;
    fract(px * py)
}

/// The glow and the characters (jellyglyph.wgsl `fs_blur_x`, `fs_blur_y`,
/// `fs_glyph`) into the grid. `scramble`: the hover's cursor x, y (CSS px),
/// radius and amount; `bucket`: its 90 ms time step.
pub fn characters(grid: &mut Grid, l: &Light, scramble: [f32; 4], bucket: f32) {
    let (cols, rows) = (grid.cols, grid.rows);
    let d = grid.dims();
    // a sum over a window, divided by its full size (cells off the edge add nothing): 7 across, then 5 down
    let mut across = vec![[0.0f32; 4]; cols * rows];
    for r in 0..rows {
        for c in 0..cols {
            let mut s = [0.0f32; 4];
            for x in c.saturating_sub(3)..(c + 4).min(cols) {
                let v = l.light[r * cols + x];
                for k in 0..4 {
                    s[k] += v[k];
                }
            }
            across[r * cols + c] = s.map(|v| v / 7.0);
        }
    }
    grid.clear();
    for r in 0..rows {
        for c in 0..cols {
            let mut halo = [0.0f32; 4];
            for y in r.saturating_sub(2)..(r + 3).min(rows) {
                let v = across[y * cols + c];
                for k in 0..4 {
                    halo[k] += v[k];
                }
            }
            let halo = halo.map(|v| v / 5.0);
            let i = r * cols + c;
            let (own4, tent) = (l.light[i], l.tent[i]);
            let own = own4[3];
            let a = own + halo[3] * 0.7;
            if a < 0.03 {
                continue;
            }
            let big_l = 1.0 - (-a * 1.3).exp(); // tone-map summed light to 0..1
            if big_l < 0.05 {
                continue;
            }
            let hot = (big_l - 0.75).max(0.0) * 2.0; // brightest spots run towards white
            let f = 0.25 + 0.95 * big_l;
            let rgb = [0, 1, 2].map(|k| {
                let c0 = (own4[k] + halo[k] * 0.7) / a * 255.0;
                let c = c0 * f + (255.0 - c0 * f) * hot * 0.6;
                ((c / 6.0 + 0.5).floor() * 6.0).clamp(0.0, 255.0) as u8 // colours in steps of 6
            });
            // atlas slots: 0-3 glow specks . ' ` :   4-7 tentacle strokes | ! : ;   8-18 the ramp
            let mut g = if own < a * 0.35 {
                (big_l * 2.0 * 4.0).floor().min(3.0)
            } else if tent > own * 0.6 {
                4.0 + ((1.0 - big_l) * 4.0).floor().min(3.0)
            } else {
                8.0 + (big_l * 11.0 + 0.5).floor().clamp(1.0, 11.0) - 1.0
            };
            // hover: cells near the cursor dissolve into shading blocks (slots 19-21),
            // picked by brightness with a little jitter
            if scramble[3] > 0.0 {
                let (dx, dy) = ((c as f32 + 0.5) * d.cw - scramble[0], (r as f32 + 0.5) * d.ch - scramble[1]);
                let dist = (dx * dx + dy * dy).sqrt() / scramble[2];
                if dist < 1.0 && hash21(c as f32 + bucket * 0.618, r as f32 + bucket * 0.618) < scramble[3] * (1.0 - dist * dist) {
                    g = 19.0 + (big_l * 3.0 + (hash21(c as f32 * 1.37 + bucket * 0.31, r as f32 * 1.37 + bucket * 0.31) - 0.5) * 0.8).floor().clamp(0.0, 2.0);
                }
            }
            grid.put_bytes(i, g as u8 + 1, rgb);
        }
    }
}
