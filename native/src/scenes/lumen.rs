//! Things that make their own light (the galaxy): a shape made of points whose
//! light adds up per character cell. A cell's light picks its character, the
//! faintest breaking up into specks, and a soft glow of the same light lies
//! behind the characters.
//!
//! A scene brings its points: a vertex shader (`vs_point`, after points.wgsl
//! and lumen_points.wgsl) for the graphics card, and the same light worked out
//! in Rust, one [r, g, b] a cell, for the CPU.

mod cpu;

use std::ops::Range;

use super::night::{self, Flags, LIGHT_PASS};
use super::points::{GLYPHS, PointLight};
use super::{Device, Target};
use crate::cpu::{Frame, in_bands, threads};
use crate::gpu::{CELLS, Dims, FULL, FontSize, Gpu, Layers, PassSpec, TexSpec};
use crate::noise::hash3;

pub struct Lumen {
    pub dims: Dims,
    glow: f32,
    draws: Draws,
}
enum Draws {
    Gpu(Box<OnCard>),
    Cpu(Box<cpu::Picture>),
}
struct OnCard {
    points: PointLight,
    layers: Layers,
}

impl Lumen {
    /// `vs`: the scene's vertex shader; `rows`: rows of characters to the
    /// screen (a tall screen gets more, sized by its width); `glow`: how strong
    /// the light behind them is
    pub fn new(gpu: Device, to: Target, name: &str, vs: &str, rows: f32, glow: f32) -> Lumen {
        let tall = to.px_h as f32 / (1.1 * to.px_w as f32);
        let dims = Dims::new(to.px_w, to.px_h, to.dpr, FontSize { rows: rows * tall.max(1.0), min: 5.0, max: f32::INFINITY, line: 1.02 });
        let draws = match gpu {
            Some(gpu) => Draws::Gpu(Box::new(OnCard::new(gpu, to, name, vs, dims))),
            None => Draws::Cpu(Box::new(cpu::Picture::new(dims))),
        };
        Lumen { dims, glow, draws }
    }

    /// A cell's size in screen heights, and the grid (points.rs x[0])
    pub fn first(&self) -> [f32; 4] {
        let d = self.dims;
        [d.cw / d.h, d.ch / d.h, d.cols as f32, d.rows as f32]
    }

    /// The light of each of `count` points, so a thing `size` screen heights big
    /// is as bright whatever its size, the characters' and the number of points
    pub fn gain(&self, size: f64, count: u32) -> f32 {
        let d = self.dims;
        (size * size * (d.h * d.h / (d.cw * d.ch)) as f64 / count as f64) as f32
    }

    /// The glow reaches as far on the screen whatever the characters' size, and as far across as down
    fn numbers(&self) -> [f32; 4] {
        let d = self.dims;
        let step = 1.1 * d.h / d.font_px / 180.0;
        [step * d.ch / d.cw, step, self.glow, 0.0]
    }

    /// On the graphics card: `count` points with the scene's numbers (x[1..])
    pub fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, t: f32, count: u32, numbers: Vec<[f32; 4]>) {
        let (first, picture) = (self.first(), self.numbers());
        if let Draws::Gpu(card) = &mut self.draws {
            card.points.add(gpu, first, &[(count, numbers)]);
            card.layers.draw(gpu, target, t, 0.0, 0.0, &[picture]);
        }
    }

    /// On the CPU: `light`, one [r, g, b] a cell
    pub fn paint_cpu(&mut self, frame: &mut Frame, light: &[[f32; 3]]) {
        let picture = self.numbers();
        if let Draws::Cpu(p) = &mut self.draws {
            p.draw(frame, light, picture);
        }
    }
}

impl OnCard {
    fn new(gpu: &Gpu, to: Target, name: &str, vs: &str, dims: Dims) -> OnCard {
        let points = PointLight::new(gpu, name, &[include_str!("lumen_points.wgsl"), vs].concat(), dims, 1);
        let head = night::consts(Flags { direct: true, ..Default::default() }, false);
        let parts = [include_str!("../common.wgsl"), &head, include_str!("../night.wgsl"), include_str!("lumen.wgsl"), LIGHT_PASS];
        // 0 the characters, 1 the light blurred across, 2 the glow; 3 the points' light
        let made = [TexSpec { size: None, format: FULL }, CELLS, CELLS];
        const BLEND: Option<u32> = Some(4);
        let passes = [
            PassSpec { entry: "fs_across", uniform: true, out: &[1], ins: &[(5, 3)], atlas: None, sampler: BLEND },
            PassSpec { entry: "fs_glow", uniform: true, out: &[2], ins: &[(5, 1)], atlas: None, sampler: BLEND },
            PassSpec { entry: "fs_light", uniform: true, out: &[0], ins: &[(3, 3)], atlas: None, sampler: None },
            PassSpec { entry: "fs_picture", uniform: true, out: &[], ins: &[(1, 0), (6, 2)], atlas: Some(2), sampler: BLEND },
        ];
        let layers = Layers::new(gpu, to.format, dims, name, &parts, GLYPHS, &made, vec![points.acc.clone()], &passes, night::X_LEN);
        OnCard { points, layers }
    }
}

/// lumen_points.wgsl `lump`: smooth noise in space, 0..1
#[inline]
pub fn lump(x: f32, y: f32, z: f32) -> f32 {
    let (i, j, k) = (x.floor(), y.floor(), z.floor());
    let ease = |f: f32| f * f * (3.0 - 2.0 * f);
    let (u, v, w) = (ease(x - i), ease(y - j), ease(z - k));
    let (i, j, k) = (i as i32 + 100, j as i32 + 100, k as i32 + 100);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let flat = |k: i32| mix(mix(hash3(i, j, k), hash3(i + 1, j, k), u), mix(hash3(i, j + 1, k), hash3(i + 1, j + 1, k), u), v);
    mix(flat(k), flat(k + 1), w)
}
/// lumen_points.wgsl `gauss`: point i's own bell-curve number `k`
pub fn gauss(i: i32, k: i32) -> f32 {
    (-2.0 * (1.0 - 0.9999 * hash3(i, k, 1)).ln()).sqrt() * (std::f32::consts::TAU * hash3(i, k, 2)).cos()
}

/// One thread's share of the cells' light, which points are added to
pub struct Sheet<'a> {
    cells: &'a mut [[f32; 3]],
    /// cells to a screen height, across and down; the grid
    across: f32,
    down: f32,
    cols: usize,
    rows: usize,
}
impl Sheet<'_> {
    /// A point's light into the cell it falls in (points.wgsl `cellPos`; off the picture it is dropped)
    #[inline(always)]
    pub fn put(&mut self, x: f32, y: f32, light: [f32; 3]) {
        if !(x >= 0.0 && y >= 0.0) {
            return;
        }
        let (c, r) = ((x * self.across) as usize, (y * self.down) as usize);
        if c < self.cols && r < self.rows {
            for (v, l) in self.cells[r * self.cols + c].iter_mut().zip(light) {
                *v += l;
            }
        }
    }
}

/// `count` points shared out between threads: `each` puts a range of them on
/// its thread's own sheet, and the sheets are added together. Returns every
/// cell's light (`cells` is kept by the scene, so its memory is used again).
pub fn add_up<'a>(first: [f32; 4], count: usize, cells: &'a mut Vec<[f32; 3]>, each: impl Fn(Range<usize>, &mut Sheet) + Sync) -> &'a [[f32; 3]] {
    let (cols, rows) = (first[2] as usize, first[3] as usize);
    let (n, parts) = (cols * rows, threads());
    cells.clear();
    cells.resize(n * parts, [0.0; 3]);
    in_bands(cells, n, |first_part, band| {
        for (k, mine) in band.chunks_mut(n).enumerate() {
            let part = first_part + k;
            let mut sheet = Sheet { cells: mine, across: 1.0 / first[0], down: 1.0 / first[1], cols, rows };
            each(count * part / parts..count * (part + 1) / parts, &mut sheet);
        }
    });
    let (head, rest) = cells.split_at_mut(n);
    for other in rest.chunks(n) {
        for (a, b) in head.iter_mut().zip(other) {
            for k in 0..3 {
                a[k] += b[k];
            }
        }
    }
    head
}
