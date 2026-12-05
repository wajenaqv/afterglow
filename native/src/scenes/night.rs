//! The night-scene renderer (src/wallpapers/nightscene.js, scene-gl.js,
//! cells.js) for the wallpapers built on it. Two ways to use it:
//!
//!   `lit`   the scene's light is worked out per cell in its shader
//!           (`sampleCell`), then turned into characters
//!   `Grid`  the scene lays out its own characters on the CPU each frame (a
//!           glyph and a colour per cell); the shader only draws them

use super::{Device, Out, Target};
use crate::cpu;
use crate::gpu::{Dims, FONT_BOLD, FULL, FontSize, Gpu, Layers, PassSpec, TexSpec, atlas_pixels};

/// nightscene.js RAMP without the blank: a lit scene's characters, faint to bright
pub const RAMP: &str = ".:-=+*oO#%@";
pub const X_LEN: usize = 96;

#[derive(Clone, Copy, Default)]
pub struct Flags {
    /// the scene picks glyph and colour itself (its light's alpha is the glyph)
    pub direct: bool,
    /// blur the characters a touch up and down as well (filled scenes)
    pub soft: bool,
    /// scanlines and a vignette
    pub crt: bool,
    /// stretch the characters so a capital fills its row (see Dims.fill)
    pub fill: bool,
}

fn consts(flags: Flags, bytes: bool) -> String {
    format!("const DIRECT = {};\nconst BYTES = {};\nconst SOFT = {};\nconst CRT = {};\n", flags.direct, bytes, flags.soft, flags.crt)
}

const LIGHT_PASS: &str = "
@fragment
fn fs_light(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let c = vec2i(pos.xy);
  return sampleCell((vec2f(c) + 0.5) * u.cell / u.res.y, c);
}
";

/// A scene with a light pass. `wgsl` gives `sampleCell`; `extra` are data
/// textures it reads, bound as `ins` says (texture numbers start at 1: 0 is the light).
#[allow(clippy::too_many_arguments)]
pub fn lit(gpu: &Gpu, to: Target, name: &str, font: FontSize, glyphs: &str, flags: Flags, wgsl: &str, extra: Vec<wgpu::TextureView>, ins: &'static [(u32, usize)]) -> Layers {
    let dims = Dims::new(to.px_w, to.px_h, to.dpr, font);
    let head = consts(flags, false);
    let parts = [include_str!("../common.wgsl"), &head, include_str!("../night.wgsl"), wgsl, LIGHT_PASS];
    // full floats: the dithered cut-off for fading light needs them exact
    let passes = [
        PassSpec { entry: "fs_light", uniform: true, out: &[0], ins, atlas: None, sampler: None },
        PassSpec { entry: "fs_glyph", uniform: true, out: &[], ins: &[(1, 0)], atlas: Some(2), sampler: None },
    ];
    Layers::new(gpu, to.format, dims, name, &parts, glyphs, &[TexSpec { size: None, format: FULL }], extra, &passes, X_LEN)
}

/// A grid of characters a scene fills in each frame (cells.js cellBuffer),
/// drawn by the graphics card or, made without one, by the CPU (cpu::cells)
pub struct Grid {
    dims: Dims,
    pub cols: usize,
    pub rows: usize,
    /// per cell: r, g, b and the glyph's slot (0 blank, else its place in the glyphs + 1)
    cell: Vec<u8>,
    glyphs: Vec<char>,
    draws: GridDraws,
}

/// How a grid gets drawn
enum GridDraws {
    /// the night-scene shader, reading the cells as a texture
    Gpu(Layers, wgpu::Texture),
    Cpu(cpu::cells::Cells),
}

/// colours in steps of 4, like the web version's
fn q4(v: f64) -> u8 {
    ((v.clamp(0.0, 1.0) * 63.0).round() * 4.0) as u8
}

impl Grid {
    /// `glyphs`: every character the scene draws. `gpu`: None draws on the CPU.
    pub fn new(gpu: Device, to: Target, name: &str, font: FontSize, glyphs: &str, flags: Flags) -> Grid {
        let mut dims = Dims::new(to.px_w, to.px_h, to.dpr, font);
        dims.fill = flags.fill;
        let (cols, rows) = (dims.cols as usize, dims.rows as usize);
        let draws = match gpu {
            Some(gpu) => {
                let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("cells"),
                    size: wgpu::Extent3d { width: dims.cols, height: dims.rows, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                let head = consts(Flags { direct: true, ..flags }, true);
                let parts = [include_str!("../common.wgsl"), &head, include_str!("../night.wgsl")];
                let passes = [PassSpec { entry: "fs_glyph", uniform: true, out: &[], ins: &[(1, 0)], atlas: Some(2), sampler: None }];
                let layers = Layers::new(gpu, to.format, dims, name, &parts, glyphs, &[], vec![texture.create_view(&Default::default())], &passes, X_LEN);
                GridDraws::Gpu(layers, texture)
            }
            None => {
                let atlas = atlas_pixels(&dims, glyphs, FONT_BOLD);
                GridDraws::Cpu(cpu::cells::Cells::new(&atlas, glyphs.chars().count().max(1), &dims, flags.crt, flags.soft))
            }
        };
        Grid { dims, cols, rows, cell: vec![0; cols * rows * 4], glyphs: glyphs.chars().collect(), draws }
    }

    pub fn dims(&self) -> Dims {
        self.dims
    }

    pub fn clear(&mut self) {
        self.cell.fill(0);
    }

    /// A glyph's slot, for `put_slot` (0: not one of the scene's glyphs)
    pub fn slot(&self, g: char) -> u8 {
        self.glyphs.iter().position(|&c| c == g).map_or(0, |k| k as u8 + 1)
    }

    pub fn put(&mut self, i: usize, g: char, c: [f64; 3]) {
        let s = self.slot(g);
        if s != 0 {
            self.put_slot(i, s, c[0], c[1], c[2]);
        }
    }

    pub fn put_slot(&mut self, i: usize, s: u8, r: f64, g: f64, b: f64) {
        self.cell[i * 4..i * 4 + 4].copy_from_slice(&[q4(r), q4(g), q4(b), s]);
    }

    /// Put by column and row, ignoring cells off the screen
    pub fn put_at(&mut self, c: i32, r: i32, g: char, col: [f64; 3]) {
        if c >= 0 && r >= 0 && (c as usize) < self.cols && (r as usize) < self.rows {
            self.put(r as usize * self.cols + c as usize, g, col);
        }
    }

    /// A line of text from column c, skipping spaces
    pub fn text(&mut self, c: i32, r: i32, s: &str, col: [f64; 3]) {
        for (k, ch) in s.chars().enumerate() {
            if ch != ' ' {
                self.put_at(c + k as i32, r, ch, col);
            }
        }
    }

    pub fn has(&self, i: usize) -> bool {
        self.cell[i * 4 + 3] != 0
    }

    /// Send the grid to the graphics card and draw it
    pub fn draw(&mut self, gpu: &Gpu, target: &wgpu::TextureView, t: f32) {
        self.draw_to(&mut Out::Gpu(gpu, target), t);
    }

    /// Draw the grid wherever this frame goes. (A grid made for the CPU draws
    /// nothing on the graphics card and the other way round: a painter is made
    /// for one or the other.)
    pub fn draw_to(&mut self, out: &mut Out, t: f32) {
        match (&mut self.draws, out) {
            (GridDraws::Gpu(layers, texture), Out::Gpu(gpu, target)) => {
                gpu.queue.write_texture(
                    texture.as_image_copy(),
                    &self.cell,
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.cols as u32 * 4), rows_per_image: None },
                    wgpu::Extent3d { width: self.cols as u32, height: self.rows as u32, depth_or_array_layers: 1 },
                );
                layers.draw(gpu, target, t, 0.0, 0.0, &[]);
            }
            (GridDraws::Cpu(cells), Out::Cpu(frame)) => cells.draw(frame, &self.cell),
            _ => {}
        }
    }
}
