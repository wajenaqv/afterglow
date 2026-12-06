//! The sheen renderer on the CPU: sheen.wgsl's three passes in Rust, and each
//! wallpaper's `cellLight` (satin.wgsl, marble.wgsl, planet.wgsl) ported line
//! for line. Keep the two in step: a change to a .wgsl file needs the same
//! change here (compare `--still` with `--still --cpu`).
//!
//! The light is worked out once per character cell, never per pixel. Satin's
//! and marble's lines need how their phase changes from one cell to the next:
//! the GPU works out the phase again at the next cell over; here the phase is
//! worked out once on a lattice one cell larger than the grid, and the next
//! cell's value is read from it (the web's `cpuFrame` does the same).

use super::{Out, Setup};
use crate::cpu::inkwash::{Glyphs, Ink, WashCells, blur4};
use crate::cpu::{Frame, in_bands};
use crate::gpu::{Dims, FONT_BOLD, INK, atlas_pixels};
use crate::noise::{hash3, smooth, vn, vnq};
use crate::scenes::{Look, Painter};
use std::f32::consts::TAU;

/// A look's numbers (the constants at the end of each scene's .wgsl)
#[derive(Clone, Copy)]
pub struct Tone {
    wash: f32,
    wexp: f32,
    wpow: f32,
    lift: f32,
    t0: f32,
    gain: f32,
    base: f32,
    white: f32,
    dice: f32,
    jscale: f32,
    /// level strokes: 0 always "-", 1 "=" where bright, 2 always "="
    eq: u8,
    /// characters by brightness from a ramp instead of strokes
    by_tone: bool,
}

pub const SATIN: Tone = Tone {
    wash: 0.28,
    wexp: 2.0,
    wpow: 1.5,
    lift: 0.7,
    t0: 0.01,
    gain: 5.0,
    base: 2.2,
    white: 0.6,
    dice: 0.4,
    jscale: 1.0,
    eq: 1,
    by_tone: false,
};
pub const MARBLE: Tone = Tone {
    white: 0.1,
    jscale: 0.36363636,
    eq: 2,
    ..SATIN
};
pub const PLANET: Tone = Tone {
    wash: 0.4,
    wexp: 1.5,
    wpow: 1.0,
    lift: 0.0,
    t0: 0.0,
    gain: 0.0,
    base: 1.0,
    white: 0.6,
    dice: 0.2,
    jscale: 1.0,
    eq: 1,
    by_tone: true,
};

const E_DOT: f32 = 0.035;
const E_BRIGHT: f32 = 0.95;
const JITTER: f32 = 22.0;

/// The numbers one frame's cells are worked out from (the shader's `u`)
pub struct U<'a> {
    t: f32,
    flash: f32,
    p: [[f32; 4]; 8],
    at: &'a [[f32; 4]],
    c: &'a [[f32; 4]],
    setup: &'a Setup,
}

/// The lattice a scene works its phase out on (one cell larger than the grid each way)
pub struct Field<'a> {
    v: &'a [[f32; 3]],
    w: usize,
    /// the first row it holds
    r0: usize,
}

/// One cell's light and the way its lines run (px)
type Lit = ([f32; 3], [f32; 2]);
/// A wallpaper's phase at a point (scene's own three numbers)
type FieldFn = fn(&U, f32, f32) -> [f32; 3];
/// A wallpaper's cell light: P the cell's middle and pix one cell (screen heights), (c, r) the cell
type LightFn = fn(&U, &Field, [f32; 2], [f32; 2], usize, usize) -> Lit;

pub struct Scene {
    pub tone: Tone,
    pub field: Option<FieldFn>,
    pub light: LightFn,
}

pub const SATIN_SCENE: Scene = Scene {
    tone: SATIN,
    field: Some(satin_fold),
    light: satin_light,
};
pub const MARBLE_SCENE: Scene = Scene {
    tone: MARBLE,
    field: Some(marble_phase),
    light: marble_light,
};
pub const PLANET_SCENE: Scene = Scene {
    tone: PLANET,
    field: None,
    light: planet_light,
};

/// What pass 1 leaves for each cell (sheen.wgsl's three textures)
#[derive(Clone, Copy, Default)]
struct CellOut {
    /// luminance, the way the lines run, the angle dice
    l0: [f32; 4],
    /// the wash and the luminance (softened next)
    wash: [f32; 4],
    /// the light's colour and the cell's dice
    l2: [f32; 4],
}

pub struct SheenCpu {
    dims: Dims,
    frame: fn(&Dims, &Look, &Setup) -> Out,
    setup: Setup,
    scene: Scene,
    glyphs: Glyphs,
    cells: Vec<CellOut>,
    inks: Vec<Ink>,
}

impl SheenCpu {
    pub fn new(
        dims: Dims,
        glyphs: &str,
        frame: fn(&Dims, &Look, &Setup) -> Out,
        setup: Setup,
        scene: Scene,
    ) -> SheenCpu {
        let atlas = atlas_pixels(&dims, glyphs, FONT_BOLD);
        let (cols, rows) = (dims.cols as usize, dims.rows as usize);
        SheenCpu {
            glyphs: Glyphs::new(atlas, *INK, dims.cw, dims.ch, dims.dpr),
            dims,
            frame,
            setup,
            scene,
            cells: vec![CellOut::default(); cols * rows],
            inks: vec![Ink::default(); cols * rows],
        }
    }
}

impl Painter for SheenCpu {
    fn paint(&mut self, _: &crate::gpu::Gpu, _: &wgpu::TextureView, _: &Look) -> Option<String> {
        None // made for the CPU: `paint_cpu` draws it
    }

    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        let out = (self.frame)(&self.dims, look, &self.setup);
        let d = self.dims;
        let n = out.at.len().min(12);
        let u = U {
            t: look.t as f32,
            flash: out.flash,
            p: out.p,
            at: &out.at[..n],
            c: &out.c[..n],
            setup: &self.setup,
        };
        let (cols, rows) = (d.cols as usize, d.rows as usize);
        let pix = [d.cw / d.h, d.ch / d.h];
        let centre = |c: usize, r: usize| [(c as f32 + 0.5) * pix[0], (r as f32 + 0.5) * pix[1]];

        // pass 1: every cell's light
        let (tone, light, field) = (self.scene.tone, self.scene.light, self.scene.field);
        in_bands(&mut self.cells, cols, |r0, band| {
            // the phase on the lattice for this band's rows and one more, when the scene has one
            let rows_here = band.len() / cols;
            let mut v = Vec::new();
            if let Some(field) = field {
                v.reserve((cols + 1) * (rows_here + 1));
                for r in r0..=r0 + rows_here {
                    for c in 0..=cols {
                        let p = centre(c, r);
                        v.push(field(&u, p[0], p[1]));
                    }
                }
            }
            let lattice = Field { v: &v, w: cols + 1, r0 };
            for (i, cell) in band.iter_mut().enumerate() {
                let (c, r) = (i % cols, r0 + i / cols);
                let (o, dir) = light(&u, &lattice, centre(c, r), pix, c, r);
                let (y, dice) = if tone.by_tone {
                    (o[0].max(o[1]).max(o[2]), hash3(c as i32, r as i32, 11))
                } else {
                    (
                        0.3 * o[0] + 0.59 * o[1] + 0.11 * o[2],
                        ((c * 3 + r * 5) & 7) as f32 / 8.0 - 0.4375,
                    )
                };
                let dl = dir[0].hypot(dir[1]);
                let dn = if dl > 1e-9 {
                    [dir[0] / dl, dir[1] / dl]
                } else {
                    [0.0; 2]
                };
                let wash = |v: f32| {
                    let e = 1.0 - (-tone.wexp * v).exp();
                    // (the powers the looks use, without powf: it is slow)
                    tone.wash
                        * if tone.wpow == 1.0 {
                            e
                        } else if tone.wpow == 1.5 {
                            e * e.max(0.0).sqrt()
                        } else {
                            e.powf(tone.wpow)
                        }
                };
                let m = o[0].max(o[1]).max(o[2]).max(1e-3);
                *cell = CellOut {
                    l0: [y, dn[0], dn[1], dice],
                    wash: [wash(o[0]), wash(o[1]), wash(o[2]), y],
                    l2: [
                        o[0] / m,
                        o[1] / m,
                        o[2] / m,
                        1.0 - tone.dice / 2.0 + tone.dice * hash3(c as i32, r as i32, 8),
                    ],
                };
            }
        });

        // pass 2: the wash softened
        let washes: Vec<[f32; 4]> = self.cells.iter().map(|c| c.wash).collect();
        let soft = blur4(cols, rows, &washes);

        // pass 3's per-cell part: which character, in what ink
        let cells = &self.cells;
        in_bands(&mut self.inks, cols, |r0, band| {
            for (j, ink) in band.iter_mut().enumerate() {
                let i = r0 * cols + j;
                let cell = &cells[i];
                let here = cell.l0;
                let rgb_dice = cell.l2;
                let g = ((here[0] - tone.lift * soft[i][3] - tone.t0).max(0.0) * tone.gain
                    + tone.base * here[0])
                    * rgb_dice[3];
                let col = [rgb_dice[0], rgb_dice[1], rgb_dice[2]];
                let (slot, inked) = if tone.by_tone {
                    let v = 1.0 - (-1.7 * g).exp();
                    let slot = if g < 0.02 || (v < 0.16 && here[3] > (v / 0.16).powf(1.3)) {
                        -1.0
                    } else {
                        (NR_PLANET - 1.0).min((v.powf(0.85) * NR_PLANET).floor())
                    };
                    let k = (0.1 + 1.05 * v.powf(1.5)).min(1.0);
                    let white = 0.35 * smooth(0.75, 1.0, v);
                    (slot, col.map(|x| x * k + (1.0 - x * k) * white))
                } else {
                    let ge = match tone.eq {
                        2 => {
                            if g < E_DOT {
                                g
                            } else {
                                1.0
                            }
                        }
                        0 => g.min(0.9),
                        _ => g,
                    };
                    let slot = slot_for(ge, [here[1], here[2]], here[3] * tone.jscale);
                    let k = 0.1 + 0.9 * (g * 0.9).clamp(0.0, 1.0);
                    let white = ((g - 1.2) * tone.white).clamp(0.0, 0.85);
                    (slot, col.map(|x| x * k + (1.0 - x * k) * white))
                };
                *ink = if slot >= 0.0 {
                    Ink {
                        slot: slot as u8 + 1,
                        rgb: inked.map(|v| (v * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u8),
                    }
                } else {
                    Ink::default()
                };
            }
        });

        // pass 3: wash and characters to the screen
        self.glyphs.draw(
            frame,
            &WashCells {
                rgb: &soft,
                cols,
                rows,
            },
            &self.inks,
            |_, _| {},
        );
        out.over
    }
}

/// planet's ramp ".:-=+*#%@" has nine characters
const NR_PLANET: f32 = 9.0;

/// Which character for light g and lines running d: 0 . 1 - 2 / 3 | 4 \ 5 =, or -1
fn slot_for(g: f32, d: [f32; 2], jit: f32) -> f32 {
    if g < E_DOT {
        return -1.0;
    }
    if d[0] * d[0] + d[1] * d[1] < 1e-8 {
        return 0.0;
    }
    let a = (d[1].abs() * 0.75).atan2(d[0].abs()) * 57.29578 + jit * JITTER; // cells are taller than wide
    if a < 22.0 {
        return if g > E_BRIGHT { 5.0 } else { 1.0 };
    }
    if a > 68.0 {
        return 3.0;
    }
    if d[0] * d[1] < 0.0 { 2.0 } else { 4.0 }
}

/// e^-a, or 0 where it is too small to show (exp is slow, and most
/// cells are far from most reactions)
#[inline]
fn gauss(a: f32) -> f32 {
    if a > 18.0 { 0.0 } else { (-a).exp() }
}

fn mix3(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * k,
        a[1] + (b[1] - a[1]) * k,
        a[2] + (b[2] - a[2]) * k,
    ]
}
fn rgb(v: [f32; 4]) -> [f32; 3] {
    [v[0], v[1], v[2]]
}

// ---- satin (satin.wgsl) ----
fn satin_fbm3(x: f32, y: f32) -> f32 {
    0.57 * vn(x, y, 3)
        + 0.29 * vn(2.03 * x + 17.1, 2.03 * y + 3.7, 4)
        + 0.14 * vn(4.1 * x - 7.3, 4.1 * y + 11.9, 5)
}
/// the folds' phase at (x, y), and the warp there
fn satin_fold(u: &U, x: f32, y: f32) -> [f32; 3] {
    let wx = satin_fbm3(0.9 * x + u.t * 0.01, 0.9 * y);
    let wy = satin_fbm3(0.9 * x + 7.7, 0.9 * y - u.t * 0.008);
    let ph = TAU * (3.0 * (x * u.p[0][0] + y * u.p[0][1] + 0.9 * wx) + 0.7 * wy)
        + (u.t * 0.12 + y * 2.0).sin() * 0.6;
    [ph, wx, wy]
}
fn satin_light(u: &U, f: &Field, p: [f32; 2], pix: [f32; 2], c: usize, r: usize) -> Lit {
    let i = (r - f.r0) * f.w + c;
    let [ph, wx, wy] = f.v[i];
    let gx = f.v[i + 1][0] - ph;
    let gy = f.v[i + f.w][0] - ph;
    let region = smooth(
        0.3,
        0.5,
        satin_fbm3(0.7 * p[0] + 2.0 * wx + 3.1, 0.7 * p[1] + 2.0 * wy - 1.7),
    );
    let diffuse = 0.5 + 0.5 * ph.sin();
    let spec = (ph - 0.75).cos().max(0.0).powi(6);
    let thread = 0.5 + 0.5 * (ph * 6.0 + 9.0 * wy).cos();
    let fine = thread.powi(4) * (0.3 + 0.7 * diffuse);
    let streak = thread.powi(12) * spec;
    let l = (region * (0.32 * diffuse + 0.8 * spec) * (0.8 + 0.35 * fine) + 0.25 * streak)
        * (1.0 + 0.8 * u.flash);
    let hollow = (1.0 - region) * (0.35 + 0.65 * diffuse) * 0.9;
    let line = mix3(rgb(u.p[1]), rgb(u.p[2]), ((l - 0.6) * 1.2).clamp(0.0, 1.0));
    let shade = rgb(u.p[3]);
    let mut o = [
        line[0] * l + shade[0] * hollow,
        line[1] * l + shade[1] * hollow,
        line[2] * l + shade[2] * hollow,
    ];
    for (at, cc) in u.at.iter().zip(u.c) {
        let mut m = if at[2] < 0.5 {
            let (dx, dy) = (p[0] - at[0], p[1] - at[1]);
            gauss((dx * dx + dy * dy) / 0.02)
        } else {
            let s = (p[0] * 0.83 - p[1] * 0.55 - at[3]) / 0.12;
            gauss(s * s)
        };
        m *= cc[3] * (0.25 + spec);
        for k in 0..3 {
            o[k] += (cc[k] * (0.3 + 1.1 * l) - o[k]) * m.min(1.0) + cc[k] * 0.1 * m;
        }
    }
    (o, [-gy / pix[1], gx / pix[0]])
}

// ---- marble (marble.wgsl) ----
const MS: f32 = 0.95;
const RW: f32 = 2.6;
const RB: f32 = 0.5;
const RG: f32 = 0.3;
fn marble_fbm2(x: f32, y: f32) -> f32 {
    0.84 * vnq(x, y, 1) + 0.16 * vnq(1.97 * x + 17.1, 1.97 * y + 3.7, 2)
}
fn marble_fbm3(x: f32, y: f32) -> f32 {
    0.57 * vnq(x, y, 3)
        + 0.29 * vnq(2.03 * x + 17.1, 2.03 * y + 3.7, 4)
        + 0.14 * vnq(4.1 * x - 7.3, 4.1 * y + 11.9, 5)
}
/// the bands' phase at (x, y), and the first warp there
fn marble_phase(u: &U, x: f32, y: f32) -> [f32; 3] {
    let qx = marble_fbm2(MS * x, MS * y + u.t * 0.012);
    let qy = marble_fbm2(MS * x + 5.2 - u.t * 0.01, MS * y + 1.3);
    let r = marble_fbm2(
        MS * x + 2.4 * qx + 1.7,
        MS * y + 2.4 * qy + 9.2 + u.t * 0.006,
    );
    [TAU * u.p[0][0] * (0.62 * x + 0.3 * y + 1.6 * r), qx, qy]
}
fn marble_light(u: &U, f: &Field, p: [f32; 2], pix: [f32; 2], c: usize, r: usize) -> Lit {
    let i = (r - f.r0) * f.w + c;
    let [ph, qx, qy] = f.v[i];
    let gx = f.v[i + 1][0] - ph;
    let gy = f.v[i + f.w][0] - ph;
    let spacing = TAU / gx.hypot(gy).max(1e-6);
    let e = marble_fbm3(
        1.15 * p[0] + 2.2 * qx + 4.1,
        1.15 * p[1] + 2.2 * qy - 3.3 - u.t * 0.004,
    );
    let res = smooth(1.3, 2.4, spacing);
    let env = 0.1 + 0.9 * smooth(0.27, 0.52, e);
    let diffuse = 0.5 + 0.5 * ph.sin();
    let spec = (ph - 0.75).cos().max(0.0).powi(6);
    let thread = 0.5 + 0.5 * (ph * 5.0 + 9.0 * qy).cos();
    let fine = thread.powi(4) * (0.3 + 0.7 * diffuse);
    let band = res * (0.5 * diffuse + 0.7 * spec) + (1.0 - res) * 0.45;
    let l = env
        * (band * (0.8 + 0.35 * fine) + 0.25 * res * thread.powi(12) * spec)
        * (1.0 + 0.8 * u.flash);
    let k = smooth(0.35, 1.1, l);
    let rw = 0.5 + spec;
    let base = mix3(rgb(u.p[1]), rgb(u.p[2]), k);
    let mut o = base.map(|v| v * l);
    for (at, cc) in u.at.iter().zip(u.c) {
        let d = ph - at[2];
        if d.abs() > 2.0 * RW {
            continue;
        }
        let (dx, dy) = (p[0] - at[0], p[1] - at[1]);
        let m = cc[3]
            * gauss((d / RW) * (d / RW) + (dx * dx + dy * dy) / (at[3] * at[3]))
            * rw;
        for k in 0..3 {
            o[k] += (cc[k] * (RB + 1.2 * l) - o[k]) * m.min(1.0) + cc[k] * RG * m;
        }
    }
    (o, [-gy / pix[1], gx / pix[0]])
}

// ---- planet (planet.wgsl; LOOK, RINGS, LIGHT, AURA and RING from the setup, as sheen.rs puts them in front of the shader) ----
const RR: f32 = 0.9;
const ORBIT: f32 = 0.11;
fn planet_light(u: &U, _: &Field, p: [f32; 2], _pix: [f32; 2], c: usize, r: usize) -> Lit {
    let (look, rings) = (u.setup.look, u.setup.rings);
    let (light, aura, ring) = match look {
        1 => ([-0.3, 0.3, 0.9], 0.7, 1.05),
        2 => ([-0.655, 0.702, -0.281], 0.5, 1.3),
        _ => ([-0.56, 0.36, 0.75], 1.0, 1.05),
    };
    let (cx, cy) = (c as i32, r as i32);
    let geo = u.p[0];
    let spin = u.p[1];
    let tint = u.p[2];
    let (pa, pb) = (rgb(u.p[3]), rgb(u.p[4]));
    // MT * v: the columns p5, p6, p7 times v
    let (m0, m1, m2) = (u.p[5], u.p[6], u.p[7]);
    let mt = |v: [f32; 3]| {
        [
            m0[0] * v[0] + m1[0] * v[1] + m2[0] * v[2],
            m0[1] * v[0] + m1[1] * v[1] + m2[1] * v[2],
            m0[2] * v[0] + m1[2] * v[1] + m2[2] * v[2],
        ]
    };
    let qx = (p[0] - geo[0]) / geo[2];
    let qy = (geo[1] - p[1]) / geo[2];
    let d2 = qx * qx + qy * qy;
    let gf = geo[3];
    let fl = 1.0 + 0.8 * u.flash;
    let ti = tint[3];
    let mut col = [0.0f32; 3];
    if d2 < RR * RR {
        // the globe: the point of the sphere this cell sees
        let nn = [qx / RR, qy / RR, (1.0 - d2 / (RR * RR)).sqrt()];
        let lit = (nn[0] * light[0] + nn[1] * light[1] + nn[2] * light[2]).max(0.0);
        let l = mt(nn);
        let sx = l[0] * spin[0] + l[2] * spin[1];
        let sz = l[2] * spin[0] - l[0] * spin[1];
        let bn = 0.5
            * (vn(2.0 * sx + 7.0, 5.0 * l[1] + 3.0, 3) + vn(2.0 * sz + 3.0, 5.0 * l[1] + 9.0, 4));
        let lat = l[1].clamp(-1.0, 1.0).asin();
        let band = 0.5 + 0.5 * (lat * 9.0 + 3.2 * bn).sin();
        let g1 = 0.5 * (vn(sx * gf + 31.0, l[1] * gf, 5) + vn(sz * gf + 11.0, l[1] * gf + 5.0, 6));
        let gr = 0.3 + 3.6 * g1 * g1;
        let f = match look {
            1 => {
                (0.08 + 0.62 * nn[2].powf(1.6)) * (0.62 + 0.38 * band)
                    + 0.26 * (1.0 - nn[2]).powi(4)
            }
            2 => {
                0.015
                    + 1.5 * lit.powf(0.75) * (0.7 + 0.3 * band)
                    + 0.3
                        * (1.0 - nn[2]).powi(5)
                        * smooth(-0.5, 0.3, nn[0] * light[0] + nn[1] * light[1])
            }
            _ => {
                0.045
                    + 0.12 * lit * (0.6 + 0.4 * band)
                    + 1.9 * (1.0 - nn[2]).powf(3.2) * (0.42 + 0.58 * lit.powf(0.6))
            }
        };
        let q = (0.5 - 0.5 * nn[1] + 0.12 * (band - 0.5)).clamp(0.0, 1.0);
        let ta = 0.25 * ti;
        let k = f * gr * fl * (1.0 + ta);
        col = mix3(mix3(pa, pb, q), rgb(tint), ta).map(|v| v * k);
        for (at, cc) in u.at.iter().zip(u.c) {
            if at[2] < 2.5 {
                continue;
            }
            let s = (lat - at[3]) / 0.08;
            let pp = gauss(s * s);
            for k in 0..3 {
                col[k] = col[k] * (1.0 - 0.85 * pp * cc[3].min(1.0))
                    + cc[k] * (0.8 * pp * cc[3] * gr * fl * (0.45 + 0.55 * nn[2]));
            }
        }
    } else if d2 < 2.25 * RR * RR {
        // the glow just outside the globe, stronger towards the light
        let d = d2.sqrt() / RR;
        let lit = ((qx * light[0] + qy * light[1]) / (d * RR)).max(0.0);
        let ta = (1.6 * ti).min(1.0);
        let w = aura
            * 1.1
            * (-(d - 1.0) / 0.06).exp()
            * (0.25 + 0.75 * lit.powf(0.7))
            * (0.4 + 1.2 * hash3(cx, cy, 12))
            * fl
            * (1.0 + ta);
        col = mix3(pa, rgb(tint), ta).map(|v| v * w);
    }
    if rings && d2 < 5.76 * RR * RR {
        // the rings: where this cell's ray crosses their plane
        let z = -(m0[1] * qx + m1[1] * qy) / m2[1];
        let l = mt([qx, qy, z]);
        let rr = l[0].hypot(l[2]) / RR;
        if rr > 1.24 && rr < 2.34 && !(z < 0.0 && d2 < 0.97 * RR * RR) {
            let pf = (0.25 * smooth(1.26, 1.3, rr) + 0.75 * smooth(1.48, 1.52, rr)
                - 0.97 * smooth(1.93, 1.96, rr)
                + 0.57 * smooth(2.01, 2.04, rr)
                - 0.6 * smooth(2.27, 2.32, rr))
                * (0.78 + 0.22 * (rr * 60.0).sin());
            let dl = qx * light[0] + qy * light[1] + z * light[2];
            let off = d2 + z * z - dl * dl;
            let sh = if dl < 0.0 {
                0.06 + 0.94 * smooth(0.9 * RR * RR, 1.06 * RR * RR, off)
            } else {
                1.0
            };
            let lane = (rr * gf * 0.6).floor();
            let an = l[2].atan2(l[0]) - ORBIT * ((lane + 0.5) / (gf * 0.6)).powf(-1.5) * spin[2];
            let fa = rr * gf * 0.45;
            let g1 = vn(fa * an.cos() + 40.0, fa * an.sin() + 40.0, 20 + lane as i32);
            let gr = 0.3 + 2.6 * g1 * g1;
            let mut w = ring * pf * sh * gr * fl;
            let mut rc = mix3(pb, pa, smooth(1.28, 2.3, rr));
            for (at, cc) in u.at.iter().zip(u.c) {
                let k = at[2];
                if !(0.5..=2.5).contains(&k) {
                    continue;
                }
                if k < 1.5 {
                    let s = (rr - at[3]) / 0.11;
                    let pp = gauss(s * s);
                    rc = mix3(rc, rgb(*cc), pp);
                    w *= 1.0 + 1.6 * pp;
                } else {
                    // a waiting app's ringlet: one lane in its colour
                    let s = (rr - at[3]) / 0.045;
                    let pp = gauss(s * s) * cc[3].min(1.0);
                    rc = mix3(rc, rgb(*cc), pp);
                    w += (1.25 * sh * gr * fl * cc[3] - w) * pp;
                }
            }
            for k in 0..3 {
                col[k] += rc[k] * w;
            }
        }
    }
    for (at, cc) in u.at.iter().zip(u.c) {
        if at[2] > 0.5 {
            continue;
        }
        let (dx, dy) = (p[0] - at[0], p[1] - at[1]);
        let k =
            1.3 * cc[3] * gauss((dx * dx + dy * dy) / 0.00022) * (0.6 + 0.8 * hash3(cx, cy, 13));
        for j in 0..3 {
            col[j] += cc[j] * k;
        }
    }
    if col[0] + col[1] + col[2] < 0.01 && hash3(cx, cy, 900) < 0.004 {
        // a star
        let h1 = hash3(cx, cy, 901);
        let s = (0.1 + 0.22 * h1 * h1)
            * (0.75 + 0.25 * (u.t * 0.4 + hash3(cx, cy, 902) * TAU).sin())
            * fl;
        col = [s, s, s * 1.05];
    }
    (col, [0.0, 0.0])
}
