//! Characters drawn at their true positions instead of on the grid, and plain
//! coloured triangles, laid over each other in the order asked for (what a
//! canvas 2D wallpaper does with fillText and fill). Star trails is drawn with it.
//!
//! Drawn by the graphics card (sprites.wgsl), or, made without one, on the CPU
//! (`CpuSprites` at the end of this file: the same sampling and blending).

use super::{Device, Out, Target};
use crate::cpu::{self, Frame, glyphs::Cover};
use crate::gpu::{AtlasPixels, Dims, Gpu, INK, atlas_pixels, build_atlas_in, ink_centre, shader};
use std::ops::Range;
use wgpu::util::DeviceExt;

/// One character: where its cell starts (CSS px), its slot, and its colour and alpha
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Sprite {
    pub at: [f32; 4],
    pub col: [f32; 4],
}

/// A triangle's corner (CSS px); its colour is already times its alpha
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Corner {
    pub p: [f32; 2],
    pub col: [f32; 4],
}

/// One thing a frame is made of; they are laid over each other in order
pub enum Layer<'a> {
    /// characters worked out this frame
    Chars(&'a [Sprite]),
    /// the blurred light of these characters (their colour and alpha are the glow's); one such layer a frame
    Glow(&'a [Sprite]),
    /// triangles worked out this frame
    Flat(&'a [Corner]),
    /// characters and triangles from buffers made once (`keep_sprites`, `keep_triangles`)
    KeptChars(&'a Kept<Sprite>, Range<u32>),
    KeptFlat(&'a Kept<Corner>, Range<u32>),
}

/// Characters or triangles made once: on the graphics card, or kept in memory for the CPU
pub struct Kept<T> {
    buffer: Option<wgpu::Buffer>,
    items: Vec<T>,
}

pub struct Sprites {
    pub dims: Dims,
    glyphs: Vec<char>,
    /// where each glyph's ink is centred in its cell, CSS px
    centres: Vec<(f32, f32)>,
    most: usize,
    most_flat: usize,
    draws: Draws,
}

enum Draws {
    Gpu(GpuSprites),
    Cpu(CpuSprites),
}

/// What the graphics card draws with
struct GpuSprites {
    sprite_pipe: wgpu::RenderPipeline,
    flat_pipe: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    live: wgpu::Buffer,
    live_flat: wgpu::Buffer,
    glow: Option<Glow>,
    module: wgpu::ShaderModule,
    layout: wgpu::BindGroupLayout,
}

/// A soft glow under some characters: they are drawn small into `a`, blurred across into `b` and down into `a` again
struct Glow {
    source_pipe: wgpu::RenderPipeline,
    blur_pipe: wgpu::RenderPipeline,
    show_pipe: wgpu::RenderPipeline,
    a: wgpu::TextureView,
    b: wgpu::TextureView,
    /// reading a blurring across, reading b blurring down, reading a to show it
    binds: [wgpu::BindGroup; 3],
}

/// Chrome's lift of bright text is a little weaker on big characters than on
/// the small ones the ink numbers were tuned on (measured on the clock, 21 px)
fn bright_ink(dims: &Dims) -> f32 {
    INK[1] + 0.085 * ((dims.font_px * dims.dpr - 8.0) / 13.0).clamp(0.0, 1.0)
}

impl Sprites {
    /// `most`: how many characters a frame draws at most. `gpu`: None draws on the CPU.
    pub fn new(gpu: Device, to: Target, dims: Dims, glyphs: &str, font: &[u8], most: usize) -> Sprites {
        let draws = match gpu {
            Some(gpu) => Draws::Gpu(GpuSprites::new(gpu, to, &dims, glyphs, font, most)),
            None => {
                let atlas = atlas_pixels(&dims, glyphs, font);
                Draws::Cpu(CpuSprites { atlas, cover: Cover::new([INK[0], bright_ink(&dims)]), glow: None })
            }
        };
        let centres = glyphs.chars().map(|c| ink_centre(&dims, c, font)).map(|(x, y)| (x / dims.dpr, y / dims.dpr)).collect();
        Sprites { dims, glyphs: glyphs.chars().collect(), centres, most, most_flat: 6000, draws }
    }

    /// Give it a glow, blurred like a canvas shadowBlur (or a text-shadow) of `blur` CSS px
    pub fn with_glow(self, gpu: Device, to: Target, blur: f32) -> Sprites {
        self.with_glow_as(gpu, to, blur, false)
    }
    /// `layered`: each character's shadow laid over the last (a canvas's shadowBlur), not their sum
    pub fn with_glow_as(mut self, gpu: Device, to: Target, blur: f32, layered: bool) -> Sprites {
        // a blur of B px is a gaussian of sigma B / 2; drawn smaller so that is 2 to 3 of its pixels
        let sigma = blur / 2.0;
        let shrink = (sigma / 2.5).ceil().max(1.0);
        let (w, h) = (((self.dims.w / shrink).ceil() as u32).max(1), ((self.dims.h / shrink).ceil() as u32).max(1));
        match (&mut self.draws, gpu) {
            (Draws::Gpu(g), Some(gpu)) => g.add_glow(gpu, to, w, h, sigma / shrink, layered),
            (Draws::Cpu(c), _) => c.glow = Some(CpuGlow { w: w as usize, h: h as usize, sigma: sigma / shrink, layered }),
            _ => {}
        }
        self
    }

    fn slot(&self, chr: char) -> usize {
        self.glyphs.iter().position(|&c| c == chr).unwrap_or(0)
    }

    /// Whether the atlas has this character
    pub fn has(&self, chr: char) -> bool {
        self.glyphs.contains(&chr)
    }

    /// A character in the grid cell at column c, row r (like fillText at the cell's corner)
    pub fn on_grid(&self, c: f32, r: f32, chr: char, col: [f32; 4]) -> Sprite {
        Sprite { at: [c * self.dims.cw, r * self.dims.ch, self.slot(chr) as f32, 0.0], col }
    }

    /// A character whose cell starts at (x, y), CSS px
    pub fn at(&self, x: f32, y: f32, chr: char, col: [f32; 4]) -> Sprite {
        Sprite { at: [x, y, self.slot(chr) as f32, 0.0], col }
    }

    /// A character with its ink centred on (x, y), CSS px
    pub fn centred(&self, x: f32, y: f32, chr: char, col: [f32; 4]) -> Sprite {
        let s = self.slot(chr);
        Sprite { at: [x - self.centres[s].0, y - self.centres[s].1, s as f32, 0.0], col }
    }

    /// Characters that never change (drawn as kept layers)
    pub fn keep_sprites(&self, gpu: Device, sprites: &[Sprite]) -> Kept<Sprite> {
        match gpu {
            Some(gpu) => Kept { buffer: Some(gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("kept sprites"), contents: bytemuck::cast_slice(sprites), usage: wgpu::BufferUsages::VERTEX })), items: Vec::new() },
            None => Kept { buffer: None, items: sprites.to_vec() },
        }
    }
    /// Triangles that never change
    pub fn keep_triangles(&self, gpu: Device, corners: &[Corner]) -> Kept<Corner> {
        match gpu {
            Some(gpu) => Kept { buffer: Some(gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("kept triangles"), contents: bytemuck::cast_slice(corners), usage: wgpu::BufferUsages::VERTEX })), items: Vec::new() },
            None => Kept { buffer: None, items: corners.to_vec() },
        }
    }

    /// A frame on the graphics card: the background (none: over what is there), then the layers in order
    pub fn paint(&self, gpu: &Gpu, target: &wgpu::TextureView, bg: Option<[f64; 3]>, layers: &[Layer]) {
        self.paint_to(&mut Out::Gpu(gpu, target), bg, layers);
    }

    /// A frame wherever it goes
    pub fn paint_to(&self, out: &mut Out, bg: Option<[f64; 3]>, layers: &[Layer]) {
        match (&self.draws, out) {
            (Draws::Gpu(g), Out::Gpu(gpu, target)) => g.paint(gpu, target, bg, layers, self.most, self.most_flat),
            (Draws::Cpu(c), Out::Cpu(frame)) => c.paint(frame, &self.dims, bg, layers, self.most, self.most_flat),
            _ => {}
        }
    }
}

impl GpuSprites {
    fn new(gpu: &Gpu, to: Target, dims: &Dims, glyphs: &str, font: &[u8], most: usize) -> GpuSprites {
        let device = gpu.device;
        let module = shader(gpu, "sprites", &[include_str!("../common.wgsl"), include_str!("../sprites.wgsl")]);
        let (atlas, slot) = build_atlas_in(gpu, dims, glyphs, font);
        let bright = bright_ink(dims);
        let numbers = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("sprites"),
            contents: bytemuck::cast_slice(&[dims.w, dims.h, dims.dpr, 0.0, slot.0, slot.1, INK[0], bright]),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        // both pipelines read the same things: the numbers, the atlas, a smooth sampler
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sprites"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("sprites"), bind_group_layouts: &[Some(&layout)], ..Default::default() });
        let pipeline = |vs, fs, buffers: &[Option<wgpu::VertexBufferLayout>], topology| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(vs),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState { module: &module, entry_point: Some(vs), compilation_options: Default::default(), buffers },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format: to.format, blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
                }),
                primitive: wgpu::PrimitiveState { topology, ..Default::default() },
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let sprite_attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4];
        let sprite_pipe = pipeline("vs_sprite", "fs_sprite", &[Some(wgpu::VertexBufferLayout { array_stride: 32, step_mode: wgpu::VertexStepMode::Instance, attributes: &sprite_attrs })], wgpu::PrimitiveTopology::TriangleStrip);
        let flat_attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4];
        let flat_pipe = pipeline("vs_flat", "fs_flat", &[Some(wgpu::VertexBufferLayout { array_stride: 24, step_mode: wgpu::VertexStepMode::Vertex, attributes: &flat_attrs })], wgpu::PrimitiveTopology::TriangleList);
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sprites"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: numbers.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&atlas) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });
        let live = device.create_buffer(&wgpu::BufferDescriptor { label: Some("live sprites"), size: (most * 32) as u64, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let glow = None;
        let live_flat = device.create_buffer(&wgpu::BufferDescriptor { label: Some("live triangles"), size: (6000 * 24) as u64, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        GpuSprites { sprite_pipe, flat_pipe, bind, live, live_flat, glow, module, layout }
    }

    /// The glow's pictures, `w` by `h`, blurred by `sigma` of their pixels
    fn add_glow(&mut self, gpu: &Gpu, to: Target, w: u32, h: u32, sigma: f32, layered: bool) {
        let device = gpu.device;
        let inner = wgpu::TextureFormat::Rgba8Unorm;
        let texture = || {
            device
                .create_texture(&wgpu::TextureDescriptor { label: Some("glow"), size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: inner, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] })
                .create_view(&Default::default())
        };
        let (a, b) = (texture(), texture());
        let glow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glow"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let reads = |view: &wgpu::TextureView, dir: [f32; 2]| {
            let numbers = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("glow"), contents: bytemuck::cast_slice(&[dir[0], dir[1], sigma, if layered { -1.0 } else { 1.0 }]), usage: wgpu::BufferUsages::UNIFORM });
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("glow"),
                layout: &glow_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: numbers.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
                ],
            })
        };
        let binds = [reads(&a, [1.0, 0.0]), reads(&b, [0.0, 1.0]), reads(&a, [0.0, 0.0])];
        let both = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("glow"), bind_group_layouts: &[Some(&self.layout), Some(&glow_layout)], ..Default::default() });
        let only = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("glow source"), bind_group_layouts: &[Some(&self.layout)], ..Default::default() });
        let over = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let module = &self.module;
        let pipeline = |layout: &wgpu::PipelineLayout, vs, fs, buffers: &[Option<wgpu::VertexBufferLayout>], topology, format, blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(layout),
                vertex: wgpu::VertexState { module, entry_point: Some(vs), compilation_options: Default::default(), buffers },
                fragment: Some(wgpu::FragmentState { module, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })] }),
                primitive: wgpu::PrimitiveState { topology, ..Default::default() },
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let sprite_attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4];
        let source_pipe = pipeline(&only, "vs_sprite", "fs_sprite", &[Some(wgpu::VertexBufferLayout { array_stride: 32, step_mode: wgpu::VertexStepMode::Instance, attributes: &sprite_attrs })], wgpu::PrimitiveTopology::TriangleStrip, inner, over);
        let blur_pipe = pipeline(&both, "vs", "fs_gblur", &[], wgpu::PrimitiveTopology::TriangleList, inner, None);
        let show_pipe = pipeline(&both, "vs", "fs_gshow", &[], wgpu::PrimitiveTopology::TriangleList, to.format, over);
        self.glow = Some(Glow { source_pipe, blur_pipe, show_pipe, a, b, binds });
    }

    /// A frame: the background (none: over what is there), then the layers in order
    fn paint(&self, gpu: &Gpu, target: &wgpu::TextureView, bg: Option<[f64; 3]>, layers: &[Layer], most: usize, most_flat: usize) {
        // this frame's characters and triangles go to the graphics card in one piece each
        let (mut chars, mut flat): (Vec<Sprite>, Vec<Corner>) = (Vec::new(), Vec::new());
        let mut ranges = Vec::new();
        let mut glow_range = None;
        for layer in layers {
            let range = match layer {
                Layer::Chars(c) | Layer::Glow(c) => {
                    let room = most.saturating_sub(chars.len());
                    chars.extend_from_slice(&c[..c.len().min(room)]);
                    (chars.len() - c.len().min(room)) as u32..chars.len() as u32
                }
                Layer::Flat(f) => {
                    let room = most_flat.saturating_sub(flat.len());
                    flat.extend_from_slice(&f[..f.len().min(room)]);
                    (flat.len() - f.len().min(room)) as u32..flat.len() as u32
                }
                Layer::KeptChars(_, r) | Layer::KeptFlat(_, r) => r.clone(),
            };
            if matches!(layer, Layer::Glow(_)) {
                glow_range = Some(range.clone());
            }
            ranges.push(range);
        }
        gpu.queue.write_buffer(&self.live, 0, bytemuck::cast_slice(&chars));
        gpu.queue.write_buffer(&self.live_flat, 0, bytemuck::cast_slice(&flat));
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let begin = |encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView, clear: Option<wgpu::Color>| {
            encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: None,
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: clear.map_or(wgpu::LoadOp::Load, wgpu::LoadOp::Clear), store: wgpu::StoreOp::Store } })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                })
                .forget_lifetime()
        };
        // the glow first: its characters drawn small, then blurred across and down
        if let (Some(g), Some(range)) = (&self.glow, &glow_range) {
            {
                let mut pass = begin(&mut encoder, &g.a, Some(wgpu::Color::TRANSPARENT));
                pass.set_bind_group(0, &self.bind, &[]);
                pass.set_pipeline(&g.source_pipe);
                pass.set_vertex_buffer(0, self.live.slice(..));
                pass.draw(0..4, range.clone());
            }
            for (to, k) in [(&g.b, 0), (&g.a, 1)] {
                let mut pass = begin(&mut encoder, to, Some(wgpu::Color::TRANSPARENT));
                pass.set_bind_group(0, &self.bind, &[]);
                pass.set_bind_group(1, &g.binds[k], &[]);
                pass.set_pipeline(&g.blur_pipe);
                pass.draw(0..3, 0..1);
            }
        }
        {
            let mut pass = begin(&mut encoder, target, bg.map(|bg| wgpu::Color { r: bg[0], g: bg[1], b: bg[2], a: 1.0 }));
            pass.set_bind_group(0, &self.bind, &[]);
            for (layer, range) in layers.iter().zip(ranges) {
                if range.is_empty() && !matches!(layer, Layer::Glow(_)) {
                    continue;
                }
                match layer {
                    Layer::Chars(_) => {
                        pass.set_pipeline(&self.sprite_pipe);
                        pass.set_vertex_buffer(0, self.live.slice(..));
                        pass.draw(0..4, range);
                    }
                    Layer::KeptChars(kept, _) => {
                        let Some(buffer) = &kept.buffer else { continue };
                        pass.set_pipeline(&self.sprite_pipe);
                        pass.set_vertex_buffer(0, buffer.slice(..));
                        pass.draw(0..4, range);
                    }
                    Layer::Flat(_) => {
                        pass.set_pipeline(&self.flat_pipe);
                        pass.set_vertex_buffer(0, self.live_flat.slice(..));
                        pass.draw(range, 0..1);
                    }
                    Layer::KeptFlat(kept, _) => {
                        let Some(buffer) = &kept.buffer else { continue };
                        pass.set_pipeline(&self.flat_pipe);
                        pass.set_vertex_buffer(0, buffer.slice(..));
                        pass.draw(range, 0..1);
                    }
                    Layer::Glow(_) => {
                        if let Some(g) = &self.glow {
                            pass.set_bind_group(1, &g.binds[2], &[]);
                            pass.set_pipeline(&g.show_pipe);
                            pass.draw(0..3, 0..1);
                        }
                    }
                }
            }
        }
        gpu.queue.submit([encoder.finish()]);
    }
}

// ---- on the CPU: the same pictures, worked out pixel by pixel ----

/// What the CPU draws with: the atlas as it is, and the ink weight's tables
struct CpuSprites {
    atlas: AtlasPixels,
    cover: Cover,
    glow: Option<CpuGlow>,
}

/// The glow's small picture: `w` by `h`, blurred by `sigma` of its pixels
struct CpuGlow {
    w: usize,
    h: usize,
    sigma: f32,
    layered: bool,
}

/// One frame's glow, blurred: colour times alpha and alpha per small pixel
struct GlowPic {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
    layered: bool,
    /// the frame.s height, px
    fh: usize,
    /// the part of the frame (device px: x0, y0, x1, y1) it can light
    reach: (usize, usize, usize, usize),
}

/// A layer once the frame's limits are applied
enum Part<'a> {
    Chars(&'a [Sprite]),
    Flat(&'a [Corner]),
    Glow,
}

/// Lay `c` (0..1, times alpha) with alpha `a` over a pixel: c + dst (1 - a)
#[inline]
fn over(dst: &mut u32, c: [f32; 3], a: f32) {
    let d = cpu::unpack(*dst);
    let keep = 1.0 - a;
    let mix = |k: usize| (c[k] * 255.0 + d[k] as f32 * keep + 0.5).clamp(0.0, 255.0) as u8;
    *dst = cpu::pack(mix(0), mix(1), mix(2));
}

/// An 8-bit picture's rounding (the GPU's glow pictures are 8-bit)
#[inline]
fn eight(v: f32) -> f32 {
    (v.clamp(0.0, 1.0) * 255.0).round() / 255.0
}

impl CpuSprites {
    /// The atlas's coverage at (x, y) (texel units, middles on whole numbers), blended between texels, edges repeated
    #[inline]
    fn sample(&self, x: f32, y: f32) -> f32 {
        let a = &self.atlas;
        let (xi, yi) = (x.floor(), y.floor());
        let (fx, fy) = (x - xi, y - yi);
        let at = |x: i64, y: i64| a.px[y.clamp(0, a.h as i64 - 1) as usize * a.w + x.clamp(0, a.w as i64 - 1) as usize] as f32;
        let (xi, yi) = (xi as i64, yi as i64);
        let top = at(xi, yi) + (at(xi + 1, yi) - at(xi, yi)) * fx;
        let low = at(xi, yi + 1) + (at(xi + 1, yi + 1) - at(xi, yi + 1)) * fx;
        top + (low - top) * fy
    }

    /// A character's alpha at atlas point (x, y): its coverage after the ink weight, times its own alpha
    #[inline]
    fn alpha(&self, level: usize, x: f32, y: f32, a: f32) -> f32 {
        let raw = self.sample(x, y);
        if raw <= 0.0 {
            return 0.0;
        }
        a * self.cover.get(level, (raw + 0.5).min(255.0) as u8) as f32 / 255.0
    }

    fn paint(&self, frame: &mut Frame, dims: &Dims, bg: Option<[f64; 3]>, layers: &[Layer], most: usize, most_flat: usize) {
        // the same limits as on the graphics card: `most` characters, `most_flat` corners a frame
        let (mut room, mut room_flat) = (most, most_flat);
        let mut parts = Vec::new();
        let mut glow_from: &[Sprite] = &[];
        for layer in layers {
            match layer {
                Layer::Chars(c) => {
                    let n = c.len().min(room);
                    room -= n;
                    parts.push(Part::Chars(&c[..n]));
                }
                Layer::Glow(c) => {
                    let n = c.len().min(room);
                    room -= n;
                    glow_from = &c[..n];
                    parts.push(Part::Glow);
                }
                Layer::Flat(f) => {
                    let n = f.len().min(room_flat);
                    room_flat -= n;
                    parts.push(Part::Flat(&f[..n]));
                }
                Layer::KeptChars(k, r) => parts.push(Part::Chars(&k.items[(r.start as usize).min(k.items.len())..(r.end as usize).min(k.items.len())])),
                Layer::KeptFlat(k, r) => parts.push(Part::Flat(&k.items[(r.start as usize).min(k.items.len())..(r.end as usize).min(k.items.len())])),
            }
        }
        let glow = self.glow.as_ref().filter(|_| parts.iter().any(|p| matches!(p, Part::Glow))).map(|g| self.glow_pic(g, dims, glow_from, frame.w, frame.h));
        let bg = bg.map(|c| cpu::pack(cpu::byte(c[0] as f32), cpu::byte(c[1] as f32), cpu::byte(c[2] as f32)));
        let fw = frame.w;
        cpu::in_bands(&mut frame.px, fw, |y0, band| {
            let rows = y0..y0 + band.len() / fw;
            if let Some(bg) = bg {
                band.fill(bg);
            }
            for part in &parts {
                match part {
                    Part::Chars(sprites) => {
                        for s in *sprites {
                            self.sprite(band, &rows, fw, dims.dpr, s);
                        }
                    }
                    Part::Flat(corners) => {
                        for t in corners.chunks_exact(3) {
                            triangle(band, &rows, fw, dims.dpr, t);
                        }
                    }
                    Part::Glow => {
                        if let Some(g) = &glow {
                            show_glow(band, &rows, fw, g);
                        }
                    }
                }
            }
        });
    }

    /// One character over the rows of a band (`rows`: which rows of the frame the band holds)
    fn sprite(&self, band: &mut [u32], rows: &Range<usize>, fw: usize, dpr: f32, s: &Sprite) {
        let a0 = s.col[3];
        if a0 <= 0.0 {
            return;
        }
        let (sw, sh) = (self.atlas.slot_w as f32, self.atlas.slot_h as f32);
        let (x0, y0) = (s.at[0] * dpr, s.at[1] * dpr);
        let base = s.at[2].max(0.0).floor() * sw;
        // the pixels whose middles fall inside the character's slot
        let span = |from: f32, len: f32, max: usize| ((from - 0.5).ceil().max(0.0) as usize, ((from + len - 0.5).ceil().max(0.0) as usize).min(max));
        let (px0, px1) = span(x0, sw, fw);
        let (py0, py1) = span(y0, sh, rows.end);
        let level = cpu::glyphs::level([s.col[0], s.col[1], s.col[2]]);
        for py in py0.max(rows.start)..py1 {
            let line = &mut band[(py - rows.start) * fw..(py - rows.start + 1) * fw];
            // the texel under the pixel's middle: (py + 0.5) - y0, less half a texel
            let ty = py as f32 - y0;
            for (px, dst) in line.iter_mut().enumerate().take(px1).skip(px0) {
                let a = self.alpha(level, base + px as f32 - x0, ty, a0);
                if a > 0.0 {
                    over(dst, [s.col[0] * a, s.col[1] * a, s.col[2] * a], a);
                }
            }
        }
    }

    /// The glow of these characters: drawn small, blurred across and down (sprites.wgsl fs_gblur)
    fn glow_pic(&self, g: &CpuGlow, dims: &Dims, sprites: &[Sprite], fw: usize, fh: usize) -> GlowPic {
        let (w, h) = (g.w, g.h);
        let (sx, sy) = (dims.w / w as f32, dims.h / h as f32); // CSS px per small pixel
        let (sw, sh) = (self.atlas.slot_w as f32, self.atlas.slot_h as f32);
        let mut px = vec![[0.0f32; 4]; w * h];
        for s in sprites {
            if s.col[3] <= 0.0 {
                continue;
            }
            let level = cpu::glyphs::level([s.col[0], s.col[1], s.col[2]]);
            let base = s.at[2].max(0.0).floor() * sw;
            // small pixels whose middles fall inside the character's slot (CSS px)
            let (qw, qh) = (sw / dims.dpr, sh / dims.dpr);
            let i0 = ((s.at[0] / sx - 0.5).ceil().max(0.0) as usize).min(w);
            let i1 = (((s.at[0] + qw) / sx - 0.5).ceil().max(0.0) as usize).min(w);
            let j0 = ((s.at[1] / sy - 0.5).ceil().max(0.0) as usize).min(h);
            let j1 = (((s.at[1] + qh) / sy - 0.5).ceil().max(0.0) as usize).min(h);
            for j in j0..j1 {
                let ty = ((j as f32 + 0.5) * sy - s.at[1]) * dims.dpr - 0.5;
                for i in i0..i1 {
                    let tx = ((i as f32 + 0.5) * sx - s.at[0]) * dims.dpr - 0.5;
                    let a = self.alpha(level, base + tx, ty, s.col[3]);
                    if a > 0.0 {
                        let p = &mut px[j * w + i];
                        let keep = 1.0 - a;
                        *p = [s.col[0] * a + p[0] * keep, s.col[1] * a + p[1] * keep, s.col[2] * a + p[2] * keep, a + p[3] * keep];
                    }
                }
            }
        }
        for p in &mut px {
            *p = p.map(eight);
        }
        // a gaussian over 17 taps, edges repeated; across, then down
        let weights: Vec<f32> = (1..=8).map(|i| (-((i * i) as f32) / (2.0 * g.sigma * g.sigma)).exp()).collect();
        let total = 1.0 + 2.0 * weights.iter().sum::<f32>();
        let blur = |src: &[[f32; 4]], dx: i64, dy: i64| -> Vec<[f32; 4]> {
            let mut out = vec![[0.0f32; 4]; w * h];
            for y in 0..h as i64 {
                for x in 0..w as i64 {
                    let at = |k: i64| src[(y + dy * k).clamp(0, h as i64 - 1) as usize * w + (x + dx * k).clamp(0, w as i64 - 1) as usize];
                    let mut s = at(0);
                    if s == [0.0; 4] && at(-8) == [0.0; 4] && at(8) == [0.0; 4] && weights.iter().enumerate().all(|(i, _)| at(i as i64 + 1) == [0.0; 4] && at(-(i as i64) - 1) == [0.0; 4]) {
                        continue;
                    }
                    for (i, wt) in weights.iter().enumerate() {
                        let (a, b) = (at(i as i64 + 1), at(-(i as i64) - 1));
                        for k in 0..4 {
                            s[k] += wt * (a[k] + b[k]);
                        }
                    }
                    out[y as usize * w + x as usize] = s.map(|v| eight(v / total));
                }
            }
            out
        };
        let px = blur(&blur(&px, 1, 0), 0, 1);
        // where it lights anything, as frame pixels (a small pixel's light reaches into its neighbours' halves)
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        for y in 0..h {
            for x in 0..w {
                if px[y * w + x][3] > 0.0 || px[y * w + x][0] > 0.0 {
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
                }
            }
        }
        let (kx, ky) = (fw as f32 / w as f32, fh as f32 / h as f32);
        let reach = if x0 >= x1 {
            (0, 0, 0, 0)
        } else {
            (((x0 as f32 - 1.0) * kx).max(0.0) as usize, ((y0 as f32 - 1.0) * ky).max(0.0) as usize, (((x1 + 1) as f32 * kx) as usize).min(fw), (((y1 + 1) as f32 * ky) as usize).min(fh))
        };
        GlowPic { w, h, px, layered: g.layered, fh, reach }
    }
}

/// The blurred glow stretched over the frame's rows in this band (sprites.wgsl fs_gshow)
fn show_glow(band: &mut [u32], rows: &Range<usize>, fw: usize, g: &GlowPic) {
    let (x0, y0, x1, y1) = g.reach;
    // small pixels per frame pixel
    let (kx, ky) = (g.w as f32 / fw as f32, g.h as f32 / g.fh as f32);
    let at = |x: i64, y: i64| g.px[y.clamp(0, g.h as i64 - 1) as usize * g.w + x.clamp(0, g.w as i64 - 1) as usize];
    for py in y0.max(rows.start)..y1.min(rows.end) {
        let v = (py as f32 + 0.5) * ky - 0.5;
        let (vi, fv) = (v.floor() as i64, v - v.floor());
        let line = &mut band[(py - rows.start) * fw..(py - rows.start + 1) * fw];
        for (px, dst) in line.iter_mut().enumerate().take(x1).skip(x0) {
            let u = (px as f32 + 0.5) * kx - 0.5;
            let (ui, fu) = (u.floor() as i64, u - u.floor());
            let (a, b, c, d) = (at(ui, vi), at(ui + 1, vi), at(ui, vi + 1), at(ui + 1, vi + 1));
            let mut s = [0.0f32; 4];
            for k in 0..4 {
                let top = a[k] + (b[k] - a[k]) * fu;
                let low = c[k] + (d[k] - c[k]) * fu;
                s[k] = top + (low - top) * fv;
            }
            if s[3] <= 0.0 {
                continue;
            }
            // layered: shadows laid over each other add up to less than their sum
            let k = if g.layered { (1.0 - (-s[3]).exp()) / s[3].max(1e-4) } else { 1.0 };
            over(dst, [s[0] * k, s[1] * k, s[2] * k], (s[3] * k).min(1.0));
        }
    }
}

/// A filled triangle (corners in CSS px, colour already times alpha) over a band's rows.
/// A pixel is in it when its middle is; a middle exactly on an edge two triangles share goes to one of them only.
fn triangle(band: &mut [u32], rows: &Range<usize>, fw: usize, dpr: f32, t: &[Corner]) {
    let p = |i: usize| (t[i].p[0] * dpr, t[i].p[1] * dpr);
    let (a, mut b, mut c) = (p(0), p(1), p(2));
    let (ca, mut cb, mut cc) = (t[0].col, t[1].col, t[2].col);
    let edge = |a: (f32, f32), b: (f32, f32), x: f32, y: f32| (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0);
    let mut area = edge(a, b, c.0, c.1);
    if area.abs() < 1e-6 {
        return;
    }
    if area < 0.0 {
        std::mem::swap(&mut b, &mut c);
        std::mem::swap(&mut cb, &mut cc);
        area = -area;
    }
    // on an edge: in when the edge runs down, or left along a row (opposite edges disagree, so a shared edge is drawn once)
    let takes = |a: (f32, f32), b: (f32, f32)| b.1 - a.1 > 0.0 || (b.1 == a.1 && b.0 - a.0 < 0.0);
    let (tb, tc, ta) = (takes(b, c), takes(c, a), takes(a, b));
    let lo = |v: f32| (v - 0.5).ceil().max(0.0) as usize;
    let x0 = lo(a.0.min(b.0).min(c.0));
    let x1 = ((a.0.max(b.0).max(c.0) - 0.5).floor().max(-1.0) + 1.0) as usize;
    let y0 = lo(a.1.min(b.1).min(c.1)).max(rows.start);
    let y1 = (((a.1.max(b.1).max(c.1) - 0.5).floor().max(-1.0) + 1.0) as usize).min(rows.end);
    let same = ca == cb && cb == cc;
    for py in y0..y1 {
        let y = py as f32 + 0.5;
        let line = &mut band[(py - rows.start) * fw..(py - rows.start + 1) * fw];
        for (px, dst) in line.iter_mut().enumerate().take(x1.min(fw)).skip(x0) {
            let x = px as f32 + 0.5;
            let (wa, wb, wc) = (edge(b, c, x, y), edge(c, a, x, y), edge(a, b, x, y));
            let inside = |w: f32, takes: bool| w > 0.0 || (w == 0.0 && takes);
            if !(inside(wa, tb) && inside(wb, tc) && inside(wc, ta)) {
                continue;
            }
            let col = if same {
                ca
            } else {
                let (ka, kb, kc) = (wa / area, wb / area, wc / area);
                [0, 1, 2, 3].map(|k| ca[k] * ka + cb[k] * kb + cc[k] * kc)
            };
            over(dst, [col[0], col[1], col[2]], col[3]);
        }
    }
}
