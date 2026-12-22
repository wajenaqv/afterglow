//! The sheen renderer on the CPU: sheen.wgsl's three passes in Rust, and each
//! wallpaper's `cellLight` (satin.wgsl, marble.wgsl, planet.wgsl, ink.wgsl, fluted.wgsl, rings.wgsl; caustics.wgsl in cpu/caustics.rs) ported line
//! for line. Keep the two in step: a change to a .wgsl file needs the same
//! change here (compare `--still` with `--still --cpu`).
//!
//! The light is worked out once per character cell, never per pixel. Satin's
//! and marble's lines need how their phase changes from one cell to the next:
//! the GPU works out the phase again at the next cell over; here the phase is
//! worked out once on a lattice one cell larger than the grid, and the next
//! cell's value is read from it (the web's `cpuFrame` does the same).

use super::{Out, Setup, hue};
use crate::cpu::inkwash::{Glyphs, Ink, WashCells, blur4};
use crate::cpu::{Frame, fast, in_bands};
use crate::gpu::{Dims, FONT_BOLD, INK, atlas_pixels};
use crate::noise::{hash3, smooth, vn, vnq};
use crate::scenes::{Look, Painter};
use std::f32::consts::TAU;

pub mod caustics;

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
    /// characters fainter than this thin out by chance (0: none do)
    specks: f32,
    /// a grain under one step of brightness in the wash, so its dark shades don't show as bands
    dither: bool,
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
    specks: 0.0,
    dither: false,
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
    specks: 0.0,
    dither: false,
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
    /// the picture's width over its height
    aspect: f32,
    /// caustics: its waves, what each cell gets (`Scene::cells`), and the cells across and down
    water: &'a [[f32; 4]],
    cells: &'a [caustics::Floor],
    grid: (usize, usize),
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

/// Caustics' floor, worked out for all cells together before any cell's light
type CellsFn = fn(&U, &Dims) -> Vec<caustics::Floor>;

pub struct Scene {
    pub tone: Tone,
    pub field: Option<FieldFn>,
    /// caustics: the light landing on each cell
    pub cells: Option<CellsFn>,
    pub light: LightFn,
}

pub const SATIN_SCENE: Scene = Scene {
    tone: SATIN,
    field: Some(satin_fold),
    cells: None,
    light: satin_light,
};
pub const MARBLE_SCENE: Scene = Scene {
    tone: MARBLE,
    field: Some(marble_phase),
    cells: None,
    light: marble_light,
};
/// ink.wgsl's look: planet's, a little brighter
pub const INK_TONE: Tone = Tone { base: 1.2, ..PLANET };

pub const INK_SCENE: Scene = Scene {
    tone: INK_TONE,
    field: None,
    cells: None,
    light: ink_light,
};
/// fluted.wgsl's look
pub const FLUTED: Tone = Tone {
    wash: 0.5,
    wexp: 1.5,
    wpow: 1.25,
    lift: 0.7,
    t0: 0.01,
    gain: 5.0,
    base: 2.0,
    white: 0.1,
    dice: 0.3,
    jscale: 1.0,
    eq: 1,
    by_tone: false,
    specks: 0.0,
    dither: false,
};
pub const FLUTED_SCENE: Scene = Scene {
    tone: FLUTED,
    field: None,
    cells: None,
    light: fluted_light,
};
/// rings.wgsl's look: fluted glass's, with a fainter wash
pub const RINGS_SCENE: Scene = Scene {
    tone: Tone { wash: 0.4, ..FLUTED },
    field: None,
    cells: None,
    light: rings_light,
};
pub const PLANET_SCENE: Scene = Scene {
    tone: PLANET,
    field: None,
    cells: None,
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
        let mut u = U {
            t: look.t as f32,
            flash: out.flash,
            p: out.p,
            at: &out.at[..n],
            c: &out.c[..n],
            setup: &self.setup,
            aspect: d.w / d.h,
            water: &out.water,
            cells: &[],
            grid: (d.cols as usize, d.rows as usize),
        };
        let own = self.scene.cells.map(|f| f(&u, &d)).unwrap_or_default();
        u.cells = &own;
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
                    if tone.wpow == 1.15 {
                        // (e^1.156, by square roots, which are quick)
                        let e = (1.0 - fast::exp(-tone.wexp * v)).max(0.0);
                        let eighth = e.sqrt().sqrt().sqrt();
                        return tone.wash * e * eighth * eighth.sqrt().sqrt();
                    }
                    let e = 1.0 - (-tone.wexp * v).exp();
                    // (the powers the looks use, without powf: it is slow)
                    tone.wash
                        * if tone.wpow == 1.0 {
                            e
                        } else if tone.wpow == 1.5 {
                            e * e.max(0.0).sqrt()
                        } else if tone.wpow == 1.25 {
                            e * e.max(0.0).sqrt().sqrt()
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
                    let thinned = tone.specks > 0.0 && (rgb_dice[3] - 1.0 + tone.dice / 2.0) / tone.dice > smooth(0.0, tone.specks, g);
                    let slot = if thinned { -1.0 } else { slot_for(ge, [here[1], here[2]], here[3] * tone.jscale) };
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
            |y, line| {
                if tone.dither {
                    grain(y, line);
                }
            },
        );
        out.over
    }
}

/// sheen.wgsl DITHER, on a row of pixels (in 1/65280ths of full light)
fn grain(y: usize, line: &mut [i32]) {
    let row: [i32; 64] = std::array::from_fn(|x| ((hash3(x as i32, y as i32 & 63, 21) - 0.5) / 128.0 * 65280.0) as i32);
    // full strength from 3% of full light, less below, so black stays black
    const FULL: i32 = 1958;
    for (x, p) in line.chunks_exact_mut(3).enumerate() {
        let top = p[0].max(p[1]).max(p[2]).min(FULL);
        let add = row[x & 63] * top / FULL;
        for v in p {
            *v = (*v + add).max(0);
        }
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

// ---- ink (ink.wgsl; LIGHT and VEIL from the setup, as sheen.rs puts them in front of the shader) ----
const INK_NS: f32 = 0.42; // the noise's swing
const INK_GAIN: f32 = 1.6;
const INK_LP: [f32; 2] = [-0.15, -0.08]; // the light inside, in the plume's own coordinates
const INK_CEIL: f32 = 0.9; // the light's soft ceiling on the ink's brightness

fn ink_fbm(x0: f32, y0: f32, s: i32) -> f32 {
    let (mut x, mut y, mut a, mut v) = (x0, y0, 0.5, 0.0);
    for i in 0..4 {
        v += a * (vnq(x, y, s + i) * 2.0 - 1.0);
        x = x * 2.03 + 1.7;
        y = y * 2.03 + 9.2;
        a *= 0.5;
    }
    v * INK_NS
}

/// ink.wgsl `ink`: the plume's light at P0 (screen heights)
fn ink_plume(u: &U, p0: [f32; 2]) -> [f32; 3] {
    let t = u.t * 0.025;
    let pc = u.p[0];
    let px = (p0[0] - pc[0]) * pc[1];
    let py = (p0[1] - 0.5) * pc[1];
    let q = [2.0 * ink_fbm(px + t * 0.6, py + t * 0.4, 1), 2.0 * ink_fbm(px + 5.2 - t * 0.5, py + 1.3 + t * 0.3, 5)];
    let r = [
        2.0 * ink_fbm(px + 2.2 * q[0] + 1.7 + t * 0.8, py + 2.2 * q[1] + 9.2, 9),
        2.0 * ink_fbm(px + 2.2 * q[0] + 8.3, py + 2.2 * q[1] + 2.8 - t * 0.7, 13),
    ];
    let ang = py.atan2(px);
    let plume = (px * 0.8 + 0.25 * r[0]).hypot(py * 1.15 + 0.25 * r[1]) - (0.42 + 0.12 * (ang * 3.0 + t * 4.0 + r[0] * 2.0).sin());
    // outside the plume (and its edge's reach) there is no ink: density, filaments and edge are all 0
    // there, so the noise only they need is skipped (the GPU works it out and multiplies by 0)
    let inside = plume < 0.255;
    let f = if inside { 2.0 * ink_fbm(px + 2.2 * r[0] + t * 0.3, py + 2.2 * r[1], 17) } else { 0.0 };
    let mask = 1.0 - smooth(-0.25, 0.12, plume);
    let ql = q[0].hypot(q[1]);
    let rl = r[0].hypot(r[1]);
    let dens = smooth(0.0, 0.9, f + 0.5 * ql - 0.1) * mask;
    // (the filament's power of 14 is 0 unless its base is near 1: skip its noise when it can't show)
    let fil_mask = 1.0 - smooth(-0.1, 0.2, plume);
    let fil = if fil_mask > 0.0 {
        (1.0 - (2.0 * ink_fbm(px * 1.8 + 1.6 * r[0] + t, py * 1.8 + 1.6 * r[1], 21)).abs() * 3.0).max(0.0).powi(14) * fil_mask
    } else {
        0.0
    };
    let edge = gauss((plume / 0.06) * (plume / 0.06)) * smooth(0.2, 0.8, rl);
    let dust = if inside { smooth(-0.35, 0.1, 2.0 * ink_fbm(px * 3.0 + 1.5 * r[0], py * 3.0 + 1.5 * r[1], 25)) } else { 0.0 };
    let (c1, c2, c3, c4, c5) = (rgb(u.p[1]), rgb(u.p[2]), rgb(u.p[3]), rgb(u.p[4]), rgb(u.p[5]));
    let mut col = mix3(c1, c2, smooth(0.0, 0.6, f * 1.6 + 0.25));
    col = mix3(col, c3, smooth(0.25, 0.9, ql) * 0.75);
    col = mix3(col, c4, smooth(0.3, 0.75, r[0].abs()) * 0.55);
    let eg = mix3(c3, c4, 0.5 + 0.5 * r[1]);
    let dp = if dens > 0.0 { dens.powf(2.4) } else { 0.0 };
    let k = (0.25 + 0.75 * dust) * (1.0 + 1.2 * u.flash) * INK_GAIN;
    let mut o = [0.0f32; 3];
    for j in 0..3 {
        o[j] = (col[j] * dp * 1.5 + (col[j] + (1.0 - col[j]) * 0.5) * fil * 1.1 + eg[j] * edge * 0.8) * k;
    }
    if u.setup.light {
        let (lx, ly) = (px - INK_LP[0], py - INK_LP[1]);
        let d2 = lx * lx + ly * ly;
        let b = 1.0 + 1.6 * gauss(d2 / 0.05);
        let wh = 0.3 * gauss(d2 / 0.02);
        let y = (o[0] + o[1] + o[2]) / 3.0;
        let yb = y * b;
        let cap = if y > 1e-4 { INK_CEIL * (1.0 - (-yb / INK_CEIL).exp()) / yb } else { 1.0 };
        let star = 1.4 * gauss(d2 / 0.00015) + 0.25 * gauss(d2 / 0.002) + 0.06 * gauss(d2 / 0.02);
        for j in 0..3 {
            o[j] = (o[j] + (y * 1.4 - o[j]) * wh) * b * cap + c5[j] * star;
        }
    }
    for (at, cc) in u.at.iter().zip(u.c) {
        let ex = p0[0] + 0.09 * r[0] / pc[1] - at[0];
        let ey = p0[1] + 0.09 * r[1] / pc[1] - at[1];
        let d2 = ex * ex + ey * ey;
        let dye = if at[2] < 0.5 {
            gauss(d2 / 0.0016) * cc[3]
        } else {
            let age = at[3];
            let rad = 0.03 + 0.13 * smooth(0.0, 4.0, age);
            gauss(d2 / (rad * rad)) * cc[3] * smooth(0.0, 0.5, age)
        };
        let m = dye.min(1.0) * 0.85;
        for j in 0..3 {
            o[j] += (cc[j] * (0.3 + 1.6 * dens + 1.2 * fil) - o[j]) * m;
        }
    }
    o
}

fn ink_light(u: &U, _: &Field, p: [f32; 2], _pix: [f32; 2], c: usize, r: usize) -> Lit {
    let mut o = ink_plume(u, p);
    let (cx, cy) = (c as i32, r as i32);
    // the far veil: faint, large, cooler, drifting slower than the plume; stars behind it dimmed
    let mut v = 0.0;
    if u.setup.veil {
        v = smooth(-0.04, 0.22, ink_fbm(p[0] * 0.55 - u.t * 0.002 + 4.1, p[1] * 0.55 + 0.3, 41)) * smooth(0.05, 0.45, p[0] / u.aspect + 0.15);
        let vc = rgb(u.p[6]);
        for j in 0..3 {
            o[j] += vc[j] * 0.75 * v;
        }
    }
    // stars as planet draws them: only in the dark, mostly faint, each twinkling slowly
    if o[0] + o[1] + o[2] < 0.01 + 0.9 * v && hash3(cx, cy, 900) < 0.004 {
        let h1 = hash3(cx, cy, 901);
        let st = (0.1 + 0.22 * h1 * h1) * (0.75 + 0.25 * (u.t * 0.4 + hash3(cx, cy, 902) * TAU).sin()) * (1.0 + u.flash) * (1.0 - 0.75 * v);
        o[0] += st;
        o[1] += st;
        o[2] += st * 1.05;
    }
    (o, [0.0, 0.0])
}

// ---- fluted glass (fluted.wgsl; the bands' hues from the setup, as sheen.rs puts them in front of the shader) ----
/// how much of each band is soft edge
const FLUTED_SOFT: [f32; 3] = [0.6, 0.6, 0.7];

fn fluted_light(u: &U, _: &Field, p: [f32; 2], pix: [f32; 2], c: usize, _r: usize) -> Lit {
    let cells = u.p[6][0];
    let per_rib = cells as usize;
    // which column of its rib this cell is: 0 is the groove
    let (k, rib) = (c % per_rib, c / per_rib);
    let w = cells * pix[0];
    let uu = (k as f32 + 0.5) / cells - 0.5;
    let xc = (rib as f32 + 0.5) * w;
    let own = hash3(rib as i32, 0, 61);
    let wav = 0.004 * (p[1] * 6.0 + rib as f32 * 1.7).sin() + 0.002 * (p[1] * 17.0 - rib as f32 * 2.9).sin();
    let edge = k == 1 || k == per_rib - 1;
    let lens = if edge { uu.signum() * 1.05 } else { uu + 1.5 * uu * uu * uu };
    let bend = w * lens * (0.88 + 0.24 * own);
    let mut o = [0.0f32; 3];
    for i in 0..3 {
        let (at, b) = (u.p[i], u.p[i + 3]);
        let far = b[2];
        let qy = p[1] - at[1];
        // the three colours' own views: glass bends blue a little more than red
        let qx = [0.9, 1.0, 1.1].map(|split| xc + wav * far - at[0] - far * bend * split);
        let along = qx.map(|x| qy * b[0] - x * b[1]);
        let fi = i as f32;
        let ripple = u.p[6][1] * at[2] * ((along[1] * 8.0 - u.p[6][2] + fi * 2.0).sin() + 0.3 * (along[1] * 17.0 + u.p[6][3] + fi).sin());
        let soft = FLUTED_SOFT[i];
        let tint = hue(u.setup.colours[i]).0;
        for j in 0..3 {
            let across = qx[j] * b[0] + qy * b[1] + ripple;
            let d2 = across * across / (at[2] * at[2]) + along[j] * along[j] / (at[3] * at[3]);
            let f = if edge {
                0.5 * gauss(d2 * 1.6)
            } else if d2 >= 1.0 {
                0.0 // outside the band
            } else {
                (1.0 - smooth(1.0 - soft, 1.0, d2.sqrt())).powf(1.4)
            };
            o[j] += (tint[j] + 0.05) * b[3] * f;
        }
    }
    for (at, cc) in u.at.iter().zip(u.c) {
        let far = at[3];
        let qx = (xc + wav * far - far * bend - at[0]) / at[2];
        let qy = (p[1] - at[1]) / 1.1 / at[2];
        let r2 = qx * qx + qy * qy;
        if r2 > 27.0 {
            continue; // too far from this light to show any of it
        }
        let r = r2.sqrt();
        let (body, hides) = if edge {
            let body = 0.5 * gauss(r2 * 1.4);
            (body, body)
        } else {
            ((1.0 - smooth(0.82, 1.0, r)) * (0.22 + 0.78 * (1.0 - r2).max(0.0).powf(1.2)), 1.0 - smooth(0.7, 1.0, r))
        };
        let glow = body + 0.12 * gauss(r2 / 1.5);
        let hide = 1.0 - 0.9 * cc[3].min(1.0) * hides;
        for j in 0..3 {
            o[j] = o[j] * hide + (cc[j] + 0.1) * cc[3] * glow;
        }
    }
    if o == [0.0; 3] {
        return (o, [0.0, 1.0]); // dark: no light reaches this cell
    }
    let through = if k == 0 {
        0.03
    } else if edge {
        0.5
    } else {
        let x = (3.0 * (uu + 0.03)).cos().max(0.0);
        0.07 + 0.93 * x * x.sqrt()
    };
    let m0 = through * (0.86 + 0.28 * own);
    o = o.map(|v| v * m0);
    // where the light is strong it burns white
    let m = o[0].max(o[1]).max(o[2]);
    let white = 0.6 * smooth(0.9, 1.8, m);
    let fl = 1.0 + 0.8 * u.flash;
    (o.map(|v| (v + (m - v) * white) * fl), [0.0, 1.0])
}

// ---- rings (rings.wgsl; their colour and what it burns towards from the setup, as sheen.rs puts them in front of the shader) ----
fn rings_light(u: &U, _: &Field, p: [f32; 2], _pix: [f32; 2], _c: usize, _r: usize) -> Lit {
    let shape = u.p[0];
    // the nearest ring's line
    let (mut best, mut j, mut v) = (1e9f32, 0, [1.0f32, 0.0]);
    for i in 0..4 {
        let q = [p[0] - u.p[2][i], p[1] - shape[3]];
        let d = (q[0].hypot(q[1]) - shape[0]).abs();
        if d < best {
            (best, j, v) = (d, i, q);
        }
    }
    let soft = u.p[1][3];
    let line = 1.0 - smooth(shape[1] - soft, shape[1] + soft, best);
    let glow = if shape[2] > 0.0 { (-(best - shape[1]).max(0.0) / shape[2]).exp() } else { 0.0 };
    let light = line + 0.45 * glow * (1.0 - line);
    // the passing band, leaning
    let along = p[0] - u.p[1][0];
    let dy = p[1] - shape[3];
    let b = (along - u.p[1][2] - 0.55 * dy) / 0.11;
    let mut k = u.p[3][j] + 0.4 * (-b * b).exp();
    // messages: a wash of the app's colour from left to right, a brighter edge in front
    let (mut wc, mut wash, mut edge) = ([0.0f32; 3], 0.0f32, 0.0f32);
    for (at, cc) in u.at.iter().zip(u.c) {
        let here = (at[0] - along / u.p[1][1] * 1.4 - 0.2 * dy).max(0.0);
        let a = (here / 0.5).clamp(0.0, 1.0) * (-(here / at[1]).powf(1.5)).exp();
        for i in 0..3 {
            wc[i] += cc[i] * a;
        }
        wash += a;
        let e = (here - 0.25) / 0.2;
        edge += (-e * e).exp();
    }
    k += 0.3 * wash.min(1.0) + 0.3 * edge.min(1.0);
    k *= 1.0 + 0.6 * u.flash;
    let held = u.p[4 + j];
    let [ink, hot, _] = u.setup.colours;
    let mut c = [0, 1, 2].map(|i| ink[i] + (held[i] - ink[i]) * held[3]);
    if wash > 0.001 {
        let w = wash.min(0.9) * if held[3] > 0.0 { 0.35 } else { 1.0 };
        c = [0, 1, 2].map(|i| c[i] + (wc[i] / wash - c[i]) * w);
    }
    // lit above rest (the band passing, a reaction), the middle of the line burns towards white
    let mid = (1.0 - best / shape[1]).clamp(0.0, 1.0);
    let burn = 0.5 * line * mid * mid * (k - 1.0).clamp(0.0, 1.0);
    let s = k * light;
    ([0, 1, 2].map(|i| (c[i] + (hot[i] - c[i]) * burn) * s), [-v[1], v[0]])
}
