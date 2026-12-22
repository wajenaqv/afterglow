//! Points of light that add up (src/wallpapers/points-gl.js), shared by the
//! attractor and silk: the scene's vertex shader places and colours every
//! point, their light is added into a cell-sized texture, lightly blurred and
//! turned into characters.
//!
//! On the CPU the same happens in Rust: the scene gives a `Vertex` function
//! that does what its vertex shader does for one point, the points are shared
//! out between threads, each adding its light into its own copy of the cells,
//! and `ink` (pointsink.wgsl `sampleCell`) turns the cells into characters for
//! a `night::Grid`.

use super::impossible::FINE;
use super::night::{self, Flags, Grid};
use super::{Device, Out, Target};
use crate::cpu::{in_bands, threads};
use crate::gpu::{Dims, Gpu, HALF, Layers, shader};
use crate::noise::{hash3, smooth};

/// No "-" or "=" (rows of them drew lines across the picture)
pub const GLYPHS: &str = ".:;+*voX#%@";
/// A draw's numbers: 32 vec4, the first filled in here (the cell's size and the grid)
pub const SLOT: usize = 512;

/// How the added-up light turns into characters (attractor.js LOOKS)
#[derive(Clone, Copy)]
pub struct Ink {
    /// the side weight of each pass of the blur (0.25 = 1 2 1)
    pub w: f32,
    /// an unsharp mask against a 5x5 surround
    pub k: f32,
    /// the tone curve: (1 - e^(-e light))^g
    pub e: f32,
    pub g: f32,
    /// light under it is a '.' in some cells (0: the first look's dithered cut-off)
    pub speck: f32,
    /// where the brightest light starts running towards white
    pub white: f32,
}
/// points-gl.js's own look: a 3x3 blur, full by the middle of the light
pub const FIRST: Ink = Ink { w: 0.25, k: 0.0, e: 1.5, g: 1.0, speck: 0.0, white: 0.65 };

/// How many points a `Vertex` works out at once
pub const LANES: usize = 8;

/// A block of points side by side: each one's place on the screen (in heights
/// from the top-left) and its light. A point with no light: x below 0.
///
/// (One array per number, rather than one array of points, so a loop over the
/// block does the same sum on eight numbers lying side by side: the compiler
/// turns it into vector instructions.)
#[derive(Default)]
pub struct Block {
    pub x: [f32; LANES],
    pub y: [f32; LANES],
    pub r: [f32; LANES],
    pub g: [f32; LANES],
    pub b: [f32; LANES],
}

/// Points on the CPU, what the scene's `vs_point` does: from the first
/// point's number and the draw's numbers (`x`, x[0] filled in), that point and
/// the next LANES - 1 into the block
pub type Vertex = fn(u32, &[[f32; 4]], &mut Block);

/// A `Vertex` for the CPU that keeps each point between frames (DEC-2: the
/// attractor carries its points, one step of the map a frame, instead of
/// working each out again from its start). `state` holds the LANES points'
/// four numbers from the last frame; `fresh`: there are none yet (the first
/// frame, and so every still): work them out in full.
pub type Carry = fn(u32, &[[f32; 4]], &mut [[f32; 4]; LANES], bool, &mut Block);

/// A `Carry` for the first draw, and its points' numbers kept between frames
struct Carried {
    vs: Carry,
    state: Vec<[f32; 4]>,
}

pub struct Points {
    pub dims: Dims,
    draws: Draws,
    ink: Ink,
    most: usize,
}

/// How the points get drawn
enum Draws {
    Gpu(Box<GpuPoints>),
    /// `vs` places the points, `cells` holds each thread's light (one copy of
    /// the cells after another), `grid` the characters
    Cpu { vs: Vertex, cells: Vec<[f32; 3]>, grid: Grid, carry: Option<Carried> },
}

/// The graphics card's side: the points' light, and the passes that turn it into characters
struct GpuPoints {
    layers: Layers,
    light: PointLight,
}

/// Points drawn on the graphics card: their pipeline and the texture their
/// light adds up in, one texel a cell (the murmuration turns it into its own picture)
pub struct PointLight {
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    numbers: wgpu::Buffer,
    pub acc: wgpu::TextureView,
}

impl Points {
    /// `vs`: the scene's vertex shader (`vs_point`), `vs_cpu` the same in Rust;
    /// `most`: how many draws a frame at most. `gpu`: None draws on the CPU.
    #[allow(clippy::too_many_arguments)]
    pub fn new(gpu: Device, to: Target, name: &str, soft: bool, vs: &str, vs_cpu: Vertex, ink: Ink, most: usize) -> Points {
        let dims = Dims::new(to.px_w, to.px_h, to.dpr, FINE);
        let flags = Flags { direct: true, soft, crt: false, fill: false };
        let draws = match gpu {
            Some(gpu) => Draws::Gpu(Box::new(GpuPoints::new(gpu, to, name, flags, vs, dims, most))),
            None => {
                let grid = Grid::new(None, to, name, FINE, GLYPHS, flags);
                Draws::Cpu { vs: vs_cpu, cells: Vec::new(), grid, carry: None }
            }
        };
        Points { dims, draws, ink, most }
    }

    /// On the CPU, draw the first draw's points with `vs`, which keeps them
    /// between frames (see `Carry`); on the graphics card nothing changes
    pub fn carrying(mut self, vs: Carry) -> Points {
        if let Draws::Cpu { carry, .. } = &mut self.draws {
            *carry = Some(Carried { vs, state: Vec::new() });
        }
        self
    }

    /// A cell's width and height in screen heights
    pub fn cell(&self) -> (f32, f32) {
        let d = self.dims;
        (d.cw / d.h, d.ch / d.h)
    }

    /// Draw a frame: each draw is how many points and their numbers (x[1..], x[0] is filled in here)
    pub fn draw(&mut self, out: &mut Out, t: f32, draws: &[(u32, Vec<[f32; 4]>)]) {
        let d = self.dims;
        let draws = &draws[..draws.len().min(self.most)];
        let first = [d.cw / d.h, d.ch / d.h, d.cols as f32, d.rows as f32];
        match &mut self.draws {
            Draws::Gpu(g) => {
                if let Out::Gpu(gpu, target) = out {
                    g.draw(gpu, target, t, first, draws, self.ink);
                }
            }
            Draws::Cpu { vs, cells, grid, carry } => {
                if matches!(out, Out::Cpu(_)) {
                    add_up(*vs, carry.as_mut(), cells, first, draws);
                    ink(self.ink, &cells[..(d.cols * d.rows) as usize], grid);
                    grid.draw_to(out, t);
                }
            }
        }
    }
}

impl GpuPoints {
    fn new(gpu: &Gpu, to: Target, name: &str, flags: Flags, vs: &str, dims: Dims, most: usize) -> GpuPoints {
        let light = PointLight::new(gpu, name, vs, dims, most);
        let layers = night::lit(gpu, to, name, FINE, GLYPHS, flags, include_str!("../pointsink.wgsl"), vec![light.acc.clone()], &[(3, 1)]);
        GpuPoints { layers, light }
    }

    fn draw(&mut self, gpu: &Gpu, target: &wgpu::TextureView, t: f32, first: [f32; 4], draws: &[(u32, Vec<[f32; 4]>)], i: Ink) {
        self.light.add(gpu, first, draws);
        self.layers.draw(gpu, target, t, 0.0, 0.0, &[[i.w, i.k, i.e, i.g], [i.speck, i.white, 0.0, 0.0]]);
    }
}

impl PointLight {
    /// `vs`: the scene's vertex shader (`vs_point`); `most`: how many draws a frame at most
    pub fn new(gpu: &Gpu, name: &str, vs: &str, dims: Dims, most: usize) -> PointLight {
        let acc = gpu
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("points light"),
                size: wgpu::Extent3d { width: dims.cols, height: dims.rows, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: HALF,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let module = shader(gpu, name, &[include_str!("../common.wgsl"), include_str!("../points.wgsl"), vs]);
        let numbers = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("points numbers"), size: (SLOT * most) as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        // one block of numbers, read at a different place for each draw (a "dynamic offset")
        let size = wgpu::BufferSize::new(SLOT as u64);
        let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("points"),
            entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: size }, count: None }],
        });
        let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("points"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &numbers, offset: 0, size }) }],
        });
        let pipeline_layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("points"), bind_group_layouts: &[Some(&layout)], ..Default::default() });
        // light adds up: each point's colour is added to what is there
        let add = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("points"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_point"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_point"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: HALF, blend: Some(wgpu::BlendState { color: add, alpha: add }), write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::PointList, ..Default::default() },
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        PointLight { pipeline, bind, numbers, acc }
    }

    /// Every draw's points into `acc`, from black (`first`: x[0], a cell's size and the grid)
    pub fn add(&self, gpu: &Gpu, first: [f32; 4], draws: &[(u32, Vec<[f32; 4]>)]) {
        let mut block = vec![0f32; SLOT / 4 * draws.len()];
        for (k, (_, x)) in draws.iter().enumerate() {
            let at = k * SLOT / 4;
            block[at..at + 4].copy_from_slice(&first);
            let flat: &[f32] = bytemuck::cast_slice(x);
            block[at + 4..at + 4 + flat.len()].copy_from_slice(flat);
        }
        gpu.queue.write_buffer(&self.numbers, 0, bytemuck::cast_slice(&block));
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.acc,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            for (k, (points, _)) in draws.iter().enumerate() {
                pass.set_bind_group(0, &self.bind, &[(k * SLOT) as u32]);
                pass.draw(0..*points, 0..1);
            }
        }
        gpu.queue.submit([encoder.finish()]);
    }
}

/// Every draw's points, their light added up per cell (points.wgsl `cellPos`:
/// a point lands in the cell it falls in; off the picture it is dropped). The
/// points are shared out between threads, each adding into its own copy of the
/// cells; then the copies are added into the first.
fn add_up(vs: Vertex, carry: Option<&mut Carried>, cells: &mut Vec<[f32; 3]>, first: [f32; 4], draws: &[(u32, Vec<[f32; 4]>)]) {
    let [cw, ch, cols, rows] = first;
    let n = (cols * rows) as usize;
    let parts = threads();
    cells.clear();
    cells.resize(n * parts, [0.0; 3]);
    // each draw's numbers as the shader sees them: x[0] in front
    let xs: Vec<Vec<[f32; 4]>> = draws.iter().map(|(_, x)| [vec![first], x.clone()].concat()).collect();
    // the first draw's kept points, each thread's share on its own (in a
    // Mutex only so the threads can each take theirs: no two want the same)
    let share = |count: usize, part: usize| (count * part / parts, count * (part + 1) / parts);
    let (carry_vs, fresh, kept) = match (carry, draws.first()) {
        (Some(c), Some(&(count, _))) => {
            let fresh = c.state.len() != count as usize;
            if fresh {
                c.state = vec![[0.0; 4]; count as usize];
            }
            let mut pieces = Vec::new();
            let mut rest = c.state.as_mut_slice();
            for part in 0..parts {
                let (from, to) = share(count as usize, part);
                let (mine, others) = rest.split_at_mut(to - from);
                pieces.push(std::sync::Mutex::new(mine));
                rest = others;
            }
            (Some(c.vs), fresh, pieces)
        }
        _ => (None, false, Vec::new()),
    };
    let kept = &kept;
    // one "row" of n cells per thread
    in_bands(cells, n, |first_part, band| {
        for (k, mine) in band.chunks_mut(n).enumerate() {
            let part = first_part + k;
            for (d, ((count, _), x)) in draws.iter().zip(&xs).enumerate() {
                // this thread's share of the draw's points
                let count = *count as usize;
                let (from, to) = share(count, part);
                let mut state = (d == 0).then_some(carry_vs).flatten().map(|cv| (cv, kept[part].lock().unwrap_or_else(|e| e.into_inner())));
                let mut b = Block::default();
                for vi in (from..to).step_by(LANES) {
                    match &mut state {
                        Some((cv, points)) => {
                            // this block's kept points (the last block may be short)
                            let here = LANES.min(to - vi);
                            let mut block = [[0f32; 4]; LANES];
                            block[..here].copy_from_slice(&points[vi - from..vi - from + here]);
                            cv(vi as u32, x, &mut block, fresh, &mut b);
                            points[vi - from..vi - from + here].copy_from_slice(&block[..here]);
                        }
                        None => vs(vi as u32, x, &mut b),
                    }
                    // (the last block may run past this share's end: those points are someone else's)
                    for l in 0..LANES.min(to - vi) {
                        // (for a place at or past 0, cutting to a whole number is floor)
                        if !(b.x[l] >= 0.0 && b.y[l] >= 0.0) {
                            continue;
                        }
                        let (cx, cy) = ((b.x[l] / cw) as usize, (b.y[l] / ch) as usize);
                        if cx < cols as usize && cy < rows as usize {
                            let p = &mut mine[cy * cols as usize + cx];
                            p[0] += b.r[l];
                            p[1] += b.g[l];
                            p[2] += b.b[l];
                        }
                    }
                }
            }
        }
    });
    let (head, rest) = cells.split_at_mut(n);
    for other in rest.chunks(n) {
        for (a, b) in head.iter_mut().zip(other) {
            a[0] += b[0];
            a[1] += b[1];
            a[2] += b[2];
        }
    }
}

/// Points on the CPU for a scene that turns their light into its own picture:
/// the first cols x rows of `cells` hold the light afterwards
pub fn light_on_cpu(vs: Vertex, cells: &mut Vec<[f32; 3]>, first: [f32; 4], draws: &[(u32, Vec<[f32; 4]>)]) {
    add_up(vs, None, cells, first, draws);
}

/// how much of its cell each character of GLYPHS covers (pointsink.wgsl INK)
pub const COVER: [f32; 11] = [0.052, 0.092, 0.124, 0.184, 0.213, 0.234, 0.284, 0.325, 0.349, 0.363, 0.461];

/// The added-up light into characters (pointsink.wgsl `sampleCell`): a light
/// blur (and maybe an unsharp mask), a tone curve, the character whose ink
/// matches the tone, and its colour
fn ink(i: Ink, light: &[[f32; 3]], grid: &mut Grid) {
    let (cols, rows) = (grid.cols, grid.rows);
    const K5: [f32; 5] = [0.0625, 0.25, 0.375, 0.25, 0.0625];
    let k3 = [i.w, 1.0 - 2.0 * i.w, i.w];
    // The shader adds up a 3 x 3 and a 5 x 5 square of cells, each cell
    // weighted by its column's weight times its row's, cells off the picture
    // left out. The same, in two steps: across each row, then down.
    let mut across3 = vec![[0.0f32; 3]; cols * rows];
    let mut across5 = vec![[0.0f32; 3]; cols * rows];
    for r in 0..rows {
        for c in 0..cols {
            let (mut s3, mut s5) = ([0.0f32; 3], [0.0f32; 3]);
            for dx in -2i32..=2 {
                let x = c as i32 + dx;
                if x < 0 || x >= cols as i32 {
                    continue;
                }
                let v = light[r * cols + x as usize];
                let w5 = K5[(dx + 2) as usize];
                for j in 0..3 {
                    s5[j] += w5 * v[j];
                }
                if dx.abs() <= 1 {
                    let w3 = k3[(dx + 1) as usize];
                    for j in 0..3 {
                        s3[j] += w3 * v[j];
                    }
                }
            }
            across3[r * cols + c] = s3;
            across5[r * cols + c] = s5;
        }
    }
    grid.clear();
    for r in 0..rows {
        for c in 0..cols {
            let (mut near, mut wide) = ([0.0f32; 3], [0.0f32; 3]);
            for dy in -2i32..=2 {
                let y = r as i32 + dy;
                if y < 0 || y >= rows as i32 {
                    continue;
                }
                let at = y as usize * cols + c;
                let w5 = K5[(dy + 2) as usize];
                for j in 0..3 {
                    wide[j] += w5 * across5[at][j];
                }
                if dy.abs() <= 1 {
                    let w3 = k3[(dy + 1) as usize];
                    for j in 0..3 {
                        near[j] += w3 * across3[at][j];
                    }
                }
            }
            let s = [0, 1, 2].map(|j| ((1.0 + i.k) * near[j] - i.k * wide[j]).max(0.0));
            let top = s[0].max(s[1]).max(s[2]);
            if top <= 0.0 {
                continue;
            }
            let full = 1.0 - (-top * i.e).exp();
            let tone = 0.44 * full.powf(i.g);
            let (ci, ri) = (c as i32, r as i32);
            // the character whose ink is nearest above the tone, lifted to match it
            let pick = || {
                let mut n = 0;
                while n < 10 && COVER[n] < tone * 1.2 {
                    n += 1;
                }
                (n, (tone / COVER[n]).min(1.0))
            };
            let (n, lift) = if i.speck <= 0.0 {
                // the first look: a dithered cut-off for the faintest light
                if tone < 0.008 + 0.016 * hash3(ci, ri, 5) {
                    continue;
                }
                pick()
            } else if tone < i.speck {
                // light under `speck` is a '.' in some cells, fewer the fainter it is
                if hash3(ci, ri, 5) >= (tone / i.speck).powf(1.5) {
                    continue;
                }
                (0, 0.8)
            } else {
                pick()
            };
            let toward_white = 0.3 * smooth(i.white, 1.0, full);
            let dither = (hash3(ci, ri, 7) - 0.5) / 63.0;
            let col = s.map(|v| {
                let v = v / top;
                ((v + (1.0 - v) * toward_white) * lift + dither).clamp(0.0, 1.0) as f64
            });
            // (put_slot keeps colours in steps of 4, as the shader does)
            grid.put_slot(r * cols + c, n as u8 + 1, col[0], col[1], col[2]);
        }
    }
}
