//! Characters drawn at their true positions instead of on the grid, and plain
//! coloured triangles, laid over each other in the order asked for (what a
//! canvas 2D wallpaper does with fillText and fill). Star trails is drawn with it.
//!
//! Drawn by the graphics card (sprites.wgsl), or, made without one, on the CPU
//! (`CpuSprites` at the end of this file: the same sampling and blending).

use super::{Device, Out, Target};
use crate::cpu::{self, Frame, glyphs::Cover};
use crate::gpu::{AtlasPixels, Dims, Gpu, INK, atlas_pixels_around, ink_centre, shader, upload_atlas};
use std::ops::Range;
use std::sync::{Arc, Mutex};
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
    /// the room round each character in the atlas, CSS px (a slot starts this far above and left of its cell)
    pad: f32,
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
        // a quarter of an em round each character: what a font draws past its cell (the top of a "/")
        // (less if the slots side by side would pass 8192 px, the largest texture every card takes)
        let room = (8192 / glyphs.chars().count().max(1)).saturating_sub((dims.cw * dims.dpr).ceil() as usize + 1) / 2;
        let pad = ((0.25 * dims.font_px * dims.dpr).ceil() as usize).min(room);
        let draws = match gpu {
            Some(gpu) => Draws::Gpu(GpuSprites::new(gpu, to, &dims, upload_atlas(gpu, atlas_pixels_around(&dims, glyphs, font, pad)), most)),
            None => {
                let atlas = atlas_pixels_around(&dims, glyphs, font, pad);
                Draws::Cpu(CpuSprites { ink: ink_rows(&atlas), atlas, cover: Cover::new([INK[0], bright_ink(&dims)]), glow: None, kept: Mutex::new(Vec::new()), ready: Mutex::new(None) })
            }
        };
        let centres = glyphs.chars().map(|c| ink_centre(&dims, c, font)).map(|(x, y)| (x / dims.dpr, y / dims.dpr)).collect();
        Sprites { dims, glyphs: glyphs.chars().collect(), centres, pad: pad as f32 / dims.dpr, most, most_flat: 6000, draws }
    }

    /// Give it a glow, blurred like a canvas shadowBlur (or a text-shadow) of `blur` CSS px
    pub fn with_glow(self, gpu: Device, to: Target, blur: f32) -> Sprites {
        self.with_glow_as(gpu, to, blur, false)
    }
    /// `layered`: each character's shadow laid over the last (a canvas's shadowBlur), not their sum
    pub fn with_glow_as(mut self, gpu: Device, to: Target, blur: f32, layered: bool) -> Sprites {
        // a blur of B px is a gaussian of sigma B / 2; drawn smaller so that is 2 to 3 of its pixels
        // and no wider than Chrome blurs: it stops at a sigma of 128 (measured)
        let sigma = (blur / 2.0).min(128.0);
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
        self.at(c * self.dims.cw, r * self.dims.ch, chr, col)
    }

    /// A character whose cell starts at (x, y), CSS px
    pub fn at(&self, x: f32, y: f32, chr: char, col: [f32; 4]) -> Sprite {
        Sprite { at: [x - self.pad, y - self.pad, self.slot(chr) as f32, 0.0], col }
    }

    /// A character with its ink centred on (x, y), CSS px
    pub fn centred(&self, x: f32, y: f32, chr: char, col: [f32; 4]) -> Sprite {
        let s = self.slot(chr);
        Sprite { at: [x - self.centres[s].0 - self.pad, y - self.centres[s].1 - self.pad, s as f32, 0.0], col }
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

    /// A frame wherever it goes: the background (none: over what is there), then the layers in order
    pub fn paint_to(&self, out: &mut Out, bg: Option<[f64; 3]>, layers: &[Layer]) {
        match (&self.draws, out) {
            (Draws::Gpu(g), Out::Gpu(gpu, target)) => g.paint(gpu, target, bg, layers, self.most, self.most_flat),
            (Draws::Cpu(c), Out::Cpu(frame)) => c.paint(frame, &self.dims, bg, layers, self.most, self.most_flat),
            _ => {}
        }
    }
}

impl GpuSprites {
    fn new(gpu: &Gpu, to: Target, dims: &Dims, (atlas, slot): (wgpu::TextureView, (f32, f32)), most: usize) -> GpuSprites {
        let device = gpu.device;
        let module = shader(gpu, "sprites", &[include_str!("../common.wgsl"), include_str!("../sprites.wgsl")]);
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
        let source_pipe = pipeline(&only, "vs_sprite", "fs_gsource", &[Some(wgpu::VertexBufferLayout { array_stride: 32, step_mode: wgpu::VertexStepMode::Instance, attributes: &sprite_attrs })], wgpu::PrimitiveTopology::TriangleStrip, inner, over);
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
    /// per atlas column: the rows it has ink in (first, last + 1; equal: none)
    ink: Vec<(usize, usize)>,
    cover: Cover,
    glow: Option<CpuGlow>,
    /// kept layers already drawn (`kept_pic`): which ones, and their picture
    kept: Mutex<Vec<(Vec<(usize, u32, u32)>, Arc<KeptPic>)>>,
    /// a kept picture laid over the frame's background once (`over_bg`):
    /// which picture, on which background, and the frame that makes
    ready: Mutex<Option<(Arc<KeptPic>, u32, Arc<Vec<u32>>)>>,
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
    /// kept layers, drawn once
    Kept(Arc<KeptPic>),
}

/// Lay `c` (0..1, times alpha) with alpha `a` over a pixel: c + dst (1 - a)
#[inline]
fn over(dst: &mut u32, c: [f32; 3], a: f32) {
    let d = *dst;
    let keep = 1.0 - a;
    // each byte of 0x00RRGGBB in place; a float cast to an integer stops at 0
    // (Rust casts saturate), so only the top needs a limit
    let mix = |c: f32, shift: u32| ((c * 255.0 + ((d >> shift) & 255) as f32 * keep + 0.5) as u32).min(255) << shift;
    *dst = mix(c[0], 16) | mix(c[1], 8) | mix(c[2], 0);
}

/// A pixel the CPU lays colour over: the frame's (0x00RRGGBB bytes) or a kept
/// picture's (premultiplied floats with alpha). `c` is already times `a`.
/// (A trait, like a Go interface, lets `sprite` and `triangle` draw into either.)
trait Blend {
    fn blend(&mut self, c: [f32; 3], a: f32);
}

impl Blend for u32 {
    #[inline]
    fn blend(&mut self, c: [f32; 3], a: f32) {
        over(self, c, a);
    }
}

impl Blend for [f32; 4] {
    #[inline]
    fn blend(&mut self, c: [f32; 3], a: f32) {
        let keep = 1.0 - a;
        *self = [c[0] + self[0] * keep, c[1] + self[1] * keep, c[2] + self[2] * keep, a + self[3] * keep];
    }
}

/// Kept layers drawn once (`CpuSprites::kept_pic`): premultiplied bytes over
/// the box x0..x1, y0..y1 of a fw by fh frame
struct KeptPic {
    fw: usize,
    fh: usize,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    px: Vec<[u8; 4]>,
}

/// A kept picture laid over the frame's rows in this band: c + dst (1 - a), in whole numbers
fn show_kept(band: &mut [u32], rows: &Range<usize>, fw: usize, pic: &KeptPic) {
    show_kept_in(band, rows, fw, pic, (0, 0, usize::MAX, usize::MAX));
}

/// The same, only inside the box (x0, y0, x1, y1) of the frame, device px
fn show_kept_in(band: &mut [u32], rows: &Range<usize>, fw: usize, pic: &KeptPic, (bx0, by0, bx1, by1): (usize, usize, usize, usize)) {
    if pic.fw != fw {
        return;
    }
    let w = pic.x1 - pic.x0;
    let (x0, x1) = (pic.x0.max(bx0), pic.x1.min(bx1));
    if x0 >= x1 {
        return;
    }
    for py in pic.y0.max(rows.start).max(by0)..pic.y1.min(rows.end).min(by1) {
        let src = &pic.px[(py - pic.y0) * w + (x0 - pic.x0)..(py - pic.y0) * w + (x1 - pic.x0)];
        let line = &mut band[(py - rows.start) * fw + x0..(py - rows.start) * fw + x1];
        for (dst, s) in line.iter_mut().zip(src) {
            if s[3] == 0 && s[0] == 0 && s[1] == 0 && s[2] == 0 {
                continue;
            }
            let d = cpu::unpack(*dst);
            let keep = 255 - s[3] as u32;
            let mix = |k: usize| (s[k] as u32 + (d[k] as u32 * keep + 127) / 255).min(255) as u8;
            *dst = cpu::pack(mix(0), mix(1), mix(2));
        }
    }
}

/// For each column of the atlas, the rows it has ink in: (first, last + 1), or (0, 0) for none
fn ink_rows(atlas: &AtlasPixels) -> Vec<(usize, usize)> {
    (0..atlas.w)
        .map(|x| {
            let mut rows = (0..atlas.h).filter(|&y| atlas.px[y * atlas.w + x] != 0);
            match rows.next() {
                Some(first) => (first, rows.last().unwrap_or(first) + 1),
                None => (0, 0),
            }
        })
        .collect()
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
        // kept layers next to each other, not yet turned into one picture
        let mut run: Vec<Part> = Vec::new();
        let mut key: Vec<(usize, u32, u32)> = Vec::new();
        let mut flush = |run: &mut Vec<Part>, key: &mut Vec<(usize, u32, u32)>, parts: &mut Vec<Part>| {
            if !run.is_empty() {
                parts.push(Part::Kept(self.kept_pic(std::mem::take(key), run, frame.w, frame.h, dims.dpr)));
                run.clear();
            }
        };
        let slice = |len: usize, r: &Range<u32>| (r.start as usize).min(len)..(r.end as usize).min(len);
        for layer in layers {
            match layer {
                Layer::KeptChars(k, r) => {
                    // (a kept layer is known by where its items live and which of them: they never change)
                    key.push((k.items.as_ptr() as usize, r.start, r.end));
                    run.push(Part::Chars(&k.items[slice(k.items.len(), r)]));
                    continue;
                }
                Layer::KeptFlat(k, r) => {
                    key.push((k.items.as_ptr() as usize, r.start, r.end));
                    run.push(Part::Flat(&k.items[slice(k.items.len(), r)]));
                    continue;
                }
                _ => flush(&mut run, &mut key, &mut parts),
            }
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
                Layer::KeptChars(..) | Layer::KeptFlat(..) => {}
            }
        }
        flush(&mut run, &mut key, &mut parts);
        // no character glowing: no glow to work out (an empty one lights nothing)
        let glow = self.glow.as_ref().filter(|_| !glow_from.is_empty() && parts.iter().any(|p| matches!(p, Part::Glow))).map(|g| self.glow_pic(g, dims, glow_from, frame.w, frame.h));
        let bg = bg.map(|c| cpu::pack(cpu::byte(c[0] as f32), cpu::byte(c[1] as f32), cpu::byte(c[2] as f32)));
        let fw = frame.w;
        // A frame that starts from a background and ends with its one kept
        // layer (heywajih's CRT): every pixel the other layers can't reach comes
        // out as the kept picture over the background, the same each frame. So
        // that is laid once (`over_bg`) and copied; only the box the other
        // layers can reach is cleared, drawn and has the kept picture laid over.
        let ready = match (bg, parts.last()) {
            (Some(bg), Some(Part::Kept(pic))) if pic.fw == fw && pic.fh == frame.h && parts.iter().filter(|p| matches!(p, Part::Kept(_))).count() == 1 => {
                Some((self.over_bg(pic, bg), pic.clone(), self.reach(&parts, glow.as_ref(), dims.dpr, fw, frame.h)))
            }
            _ => None,
        };
        // A few characters over what is there already (a date line): less work
        // than starting the threads, so drawn on this one
        let slot = self.atlas.slot_w * self.atlas.slot_h;
        let few = bg.is_none() && glow.is_none() && ready.is_none() && parts.iter().map(|p| match p { Part::Chars(c) => c.len() * slot, Part::Flat(f) => f.len() * 64, _ => usize::MAX / 8 }).sum::<usize>() < 200_000;
        let draw = |y0: usize, band: &mut [u32]| {
            let rows = y0..y0 + band.len() / fw;
            if let (Some((ready, pic, reach)), Some(bg)) = (&ready, bg) {
                band.copy_from_slice(&ready[y0 * fw..y0 * fw + band.len()]);
                let Some((x0, ry0, x1, ry1)) = *reach else { return };
                for py in ry0.max(rows.start)..ry1.min(rows.end) {
                    band[(py - rows.start) * fw + x0..(py - rows.start) * fw + x1].fill(bg);
                }
                for (i, part) in parts[..parts.len() - 1].iter().enumerate() {
                    match part {
                        Part::Glow => {
                            if let Some(g) = &glow {
                                // first: over the background only (the box was just cleared to it)
                                show_glow(band, &rows, fw, g, (i == 0).then_some(bg));
                            }
                        }
                        _ => self.draw_part(band, &rows, fw, dims.dpr, part),
                    }
                }
                show_kept_in(band, &rows, fw, pic, (x0, ry0, x1, ry1));
                return;
            }
            if let Some(bg) = bg {
                band.fill(bg);
            }
            for (i, part) in parts.iter().enumerate() {
                match part {
                    Part::Glow => {
                        if let Some(g) = &glow {
                            // first: over the background only (the band was just filled with it)
                            show_glow(band, &rows, fw, g, bg.filter(|_| i == 0));
                        }
                    }
                    Part::Kept(pic) => show_kept(band, &rows, fw, pic),
                    _ => self.draw_part(band, &rows, fw, dims.dpr, part),
                }
            }
        };
        if few {
            draw(0, &mut frame.px);
        } else {
            cpu::in_bands(&mut frame.px, fw, draw);
        }
    }

    /// Characters or triangles over the rows of a band, into the frame or a kept picture
    fn draw_part<P: Blend>(&self, band: &mut [P], rows: &Range<usize>, fw: usize, dpr: f32, part: &Part) {
        match part {
            Part::Chars(sprites) => {
                for s in *sprites {
                    self.sprite(band, rows, fw, dpr, s);
                }
            }
            Part::Flat(corners) => {
                for t in corners.chunks_exact(3) {
                    triangle(band, rows, fw, dpr, t);
                }
            }
            Part::Glow | Part::Kept(_) => {}
        }
    }

    /// Kept layers (they never change: heywajih.com's CRT layer, star trails'
    /// rock) laid over each other once into a picture of their own, and kept
    /// for the next frames: each frame then lays one picture over instead of
    /// drawing them all again.
    /// A kept picture over a frame of the background colour `bg` (packed),
    /// laid once and kept while the picture and background stay the same
    fn over_bg(&self, pic: &Arc<KeptPic>, bg: u32) -> Arc<Vec<u32>> {
        let mut ready = self.ready.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((p, b, px)) = &*ready {
            if Arc::ptr_eq(p, pic) && *b == bg {
                return px.clone();
            }
        }
        let fw = pic.fw;
        let mut px = vec![bg; fw * pic.fh];
        cpu::in_bands(&mut px, fw, |y0, band| show_kept(band, &(y0..y0 + band.len() / fw), fw, pic));
        let px = Arc::new(px);
        *ready = Some((pic.clone(), bg, px.clone()));
        px
    }

    /// The box of the frame (device px: x0, y0, x1, y1) that the parts other
    /// than kept ones can draw in: characters' slots, triangles' corners and
    /// the glow's reach, a pixel wider each way. None: they draw nothing.
    fn reach(&self, parts: &[Part], glow: Option<&GlowPic>, dpr: f32, fw: usize, fh: usize) -> Option<(usize, usize, usize, usize)> {
        let (sw, sh) = (self.atlas.slot_w as f32, self.atlas.slot_h as f32);
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        let mut add = |ax: f32, ay: f32, bx: f32, by: f32| {
            x0 = x0.min(ax);
            y0 = y0.min(ay);
            x1 = x1.max(bx);
            y1 = y1.max(by);
        };
        for part in parts {
            match part {
                Part::Chars(sprites) => {
                    for s in sprites.iter().filter(|s| s.col[3] > 0.0) {
                        let (x, y) = (s.at[0] * dpr, s.at[1] * dpr);
                        add(x, y, x + sw, y + sh);
                    }
                }
                Part::Flat(corners) => {
                    for c in *corners {
                        let (x, y) = (c.p[0] * dpr, c.p[1] * dpr);
                        add(x, y, x, y);
                    }
                }
                Part::Glow => {
                    if let Some(g) = glow {
                        let (a, b, c, d) = g.reach;
                        add(a as f32, b as f32, c as f32, d as f32);
                    }
                }
                Part::Kept(_) => {}
            }
        }
        if x0 > x1 || y0 > y1 {
            return None;
        }
        let clamp = |v: f32, max: usize| (v.max(0.0) as usize).min(max);
        let b = (clamp(x0.floor() - 1.0, fw), clamp(y0.floor() - 1.0, fh), clamp(x1.ceil() + 2.0, fw), clamp(y1.ceil() + 2.0, fh));
        (b.0 < b.2 && b.1 < b.3).then_some(b)
    }

    fn kept_pic(&self, key: Vec<(usize, u32, u32)>, run: &[Part], w: usize, h: usize, dpr: f32) -> Arc<KeptPic> {
        // (a Mutex: paint gets `&self`, and the cache changes behind it)
        let mut kept = self.kept.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((_, pic)) = kept.iter().find(|(k, pic)| *k == key && pic.fw == w && pic.fh == h) {
            return pic.clone();
        }
        // drawn in floats on transparent black (premultiplied), the rows shared out over threads
        let mut px = vec![[0.0f32; 4]; w * h];
        cpu::in_bands(&mut px, w, |y0, band| {
            let rows = y0..y0 + band.len() / w;
            for part in run {
                self.draw_part(band, &rows, w, dpr, part);
            }
        });
        // kept as bytes, and only the box where there is anything
        let (x0, y0, x1, y1) = lit_box(&px, w, h);
        let (x1, y1) = (x1.max(x0), y1.max(y0));
        let mut bytes = Vec::with_capacity((x1 - x0) * (y1 - y0));
        for y in y0..y1 {
            bytes.extend(px[y * w + x0..y * w + x1].iter().map(|p| p.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)));
        }
        let pic = Arc::new(KeptPic { fw: w, fh: h, x0, y0, x1, y1, px: bytes });
        // a few at most (a wallpaper keeps one or two runs)
        if kept.len() >= 4 {
            kept.remove(0);
        }
        kept.push((key, pic.clone()));
        pic
    }

    /// One character over the rows of a band (`rows`: which rows of the frame the band holds)
    fn sprite<P: Blend>(&self, band: &mut [P], rows: &Range<usize>, fw: usize, dpr: f32, s: &Sprite) {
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
        if px0 >= px1 {
            return;
        }
        let atlas = &self.atlas;
        let last = atlas.w as i64 - 1;
        // A character is drawn texel for pixel, so along a row the blend between
        // texels (fx) stays the same and the texel just steps by one: the
        // bilinear lookup of `sample`, with the row's work done once.
        let tx0 = base + px0 as f32 - x0;
        let (xi0, fx) = (tx0.floor() as i64, tx0 - tx0.floor());
        // Most of a slot is the room round the character, with no ink: only the
        // pixels whose four texels can hold ink are visited (`ink`: the rows
        // each atlas column has ink in). The others would all be skipped below.
        let clamp_x = |xi: i64| xi.clamp(0, last) as usize;
        let inked = |k: usize| {
            let xi = xi0 + k as i64;
            let (a, b) = (self.ink[clamp_x(xi)], self.ink[clamp_x(xi + 1)]);
            (a.0 < a.1 || b.0 < b.1).then(|| (a.0.min(b.0), a.1.max(b.1)))
        };
        let n = px1 - px0;
        let Some(k0) = (0..n).find(|&k| inked(k).is_some()) else { return };
        let k1 = (k0..n).rev().find(|&k| inked(k).is_some()).map_or(k0, |k| k + 1);
        // and the rows the ink of those columns spans
        let (ink_y0, ink_y1) = (k0..k1).filter_map(inked).fold((usize::MAX, 0), |(lo, hi), (a, b)| (lo.min(a), hi.max(b)));
        let in_ink = |y: i64| (ink_y0..ink_y1).contains(&(y.clamp(0, atlas.h as i64 - 1) as usize));
        for py in py0.max(rows.start)..py1 {
            // the texel under the pixel's middle: (py + 0.5) - y0, less half a texel
            let ty = py as f32 - y0;
            let (yi, fy) = (ty.floor() as i64, ty - ty.floor());
            if !in_ink(yi) && !in_ink(yi + 1) {
                continue;
            }
            let line = &mut band[(py - rows.start) * fw + px0 + k0..(py - rows.start) * fw + px0 + k1];
            let row = |y: i64| {
                let start = y.clamp(0, atlas.h as i64 - 1) as usize * atlas.w;
                &atlas.px[start..start + atlas.w]
            };
            let (top, low) = (row(yi), row(yi + 1));
            for (k, dst) in line.iter_mut().enumerate() {
                let xi = xi0 + (k0 + k) as i64;
                let (xa, xb) = (xi.clamp(0, last) as usize, (xi + 1).clamp(0, last) as usize);
                let (p, q, r, s4) = (top[xa], top[xb], low[xa], low[xb]);
                if p == 0 && q == 0 && r == 0 && s4 == 0 {
                    continue; // no ink anywhere near
                }
                let up = p as f32 + (q as f32 - p as f32) * fx;
                let down = r as f32 + (s4 as f32 - r as f32) * fx;
                let raw = up + (down - up) * fy;
                if raw <= 0.0 {
                    continue;
                }
                let a = a0 * self.cover.get(level, (raw + 0.5).min(255.0) as u8) as f32 / 255.0;
                if a > 0.0 {
                    dst.blend([s.col[0] * a, s.col[1] * a, s.col[2] * a], a);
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
        // each small pixel takes the average ink over the atlas pixels it covers
        // (sprites.wgsl fs_gsource): n by n taps across it, kept inside the slot
        let n = ((sx.max(sy) * dims.dpr).ceil() as usize).clamp(1, 16);
        let (tw, th) = (sx * dims.dpr / n as f32, sy * dims.dpr / n as f32);
        // The rows shared out over the threads in strips (the characters are
        // bunched up, so a thread takes the next strip when it is done): each
        // strip lays every character over its own rows, in the same order as
        // one thread would, so the sums come out the same.
        let strip = h.div_ceil(cpu::threads() * 4).max(1);
        let lay = |_: usize, first: usize, band: &mut [[f32; 4]]| {
            let rows = first..first + band.len() / w;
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
                for j in j0.max(rows.start)..j1.min(rows.end) {
                    let ty = ((j as f32 + 0.5) * sy - s.at[1]) * dims.dpr - 0.5;
                    for i in i0..i1 {
                        let tx = ((i as f32 + 0.5) * sx - s.at[0]) * dims.dpr - 0.5;
                        let mut a = 0.0;
                        for v in 0..n {
                            let y = (ty + (v as f32 + 0.5 - n as f32 / 2.0) * th).clamp(0.0, sh - 1.0);
                            for u in 0..n {
                                let x = (tx + (u as f32 + 0.5 - n as f32 / 2.0) * tw).clamp(0.0, sw - 1.0);
                                a += self.alpha(level, base + x, y, s.col[3]);
                            }
                        }
                        let a = a / (n * n) as f32;
                        if a > 0.0 {
                            let p = &mut band[(j - rows.start) * w + i];
                            let keep = 1.0 - a;
                            *p = [s.col[0] * a + p[0] * keep, s.col[1] * a + p[1] * keep, s.col[2] * a + p[2] * keep, a + p[3] * keep];
                        }
                    }
                }
            }
            for p in band.iter_mut() {
                *p = p.map(eight);
            }
        };
        // about how many taps it takes; few: less work than starting the threads
        let taps = sprites.len() * ((sw / dims.dpr / sx) as usize + 2) * ((sh / dims.dpr / sy) as usize + 2) * n * n;
        if taps < 20_000 {
            lay(0, 0, &mut px);
        } else {
            cpu::in_strips(&mut px, w, strip, lay);
        }
        // a gaussian over 17 taps, edges repeated; across, then down
        let weights: Vec<f32> = (1..=8).map(|i| (-((i * i) as f32) / (2.0 * g.sigma * g.sigma)).exp()).collect();
        let total = 1.0 + 2.0 * weights.iter().sum::<f32>();
        // Only the box the characters lit, grown by the blur's reach, can come out
        // lit: everything outside it stays 0 and isn't worked out at all
        let (x0, y0, x1, y1) = lit_box(&px, w, h);
        let px = if x0 >= x1 {
            px
        } else {
            let (gx0, gx1) = (x0.saturating_sub(8), (x1 + 8).min(w));
            let (gy0, gy1) = (y0.saturating_sub(8), (y1 + 8).min(h));
            // across over the lit rows (as wide as the blur reaches), then down
            // over the grown box; the rows shared out over threads
            let blur = |src: &[[f32; 4]], dx: i64, dy: i64, (bx0, by0, bx1, by1): (usize, usize, usize, usize)| -> Vec<[f32; 4]> {
                let mut out = vec![[0.0f32; 4]; w * h];
                let rows = |first: usize, band: &mut [[f32; 4]]| {
                    for (r, row) in band.chunks_mut(w).enumerate() {
                        let y = (first + r) as i64;
                        if (y as usize) < by0 || (y as usize) >= by1 {
                            continue;
                        }
                        for x in bx0 as i64..bx1 as i64 {
                            let at = |k: i64| src[(y + dy * k).clamp(0, h as i64 - 1) as usize * w + (x + dx * k).clamp(0, w as i64 - 1) as usize];
                            let mut s = at(0);
                            for (i, wt) in weights.iter().enumerate() {
                                let (a, b) = (at(i as i64 + 1), at(-(i as i64) - 1));
                                for k in 0..4 {
                                    s[k] += wt * (a[k] + b[k]);
                                }
                            }
                            row[x as usize] = s.map(|v| eight(v / total));
                        }
                    }
                };
                // a small box: less work than starting the threads
                if (bx1 - bx0) * (by1 - by0) < 20_000 {
                    rows(0, &mut out);
                } else {
                    cpu::in_bands(&mut out, w, rows);
                }
                out
            };
            blur(&blur(&px, 1, 0, (gx0, y0, gx1, y1)), 0, 1, (gx0, gy0, gx1, gy1))
        };
        // where it lights anything, as frame pixels (a small pixel's light reaches into its neighbours' halves)
        let (x0, y0, x1, y1) = lit_box(&px, w, h);
        let (kx, ky) = (fw as f32 / w as f32, fh as f32 / h as f32);
        let reach = if x0 >= x1 {
            (0, 0, 0, 0)
        } else {
            (((x0 as f32 - 1.0) * kx).max(0.0) as usize, ((y0 as f32 - 1.0) * ky).max(0.0) as usize, (((x1 + 1) as f32 * kx) as usize).min(fw), (((y1 + 1) as f32 * ky) as usize).min(fh))
        };
        GlowPic { w, h, px, layered: g.layered, fh, reach }
    }
}

/// The smallest box (x0, y0, x1, y1; ends not included) holding every small
/// pixel with any light or alpha; x0 >= x1 when there is none
fn lit_box(px: &[[f32; 4]], w: usize, h: usize) -> (usize, usize, usize, usize) {
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if px[y * w + x] != [0.0; 4] {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
    }
    (x0, y0, x1, y1)
}

/// The blurred glow stretched over the frame's rows in this band (sprites.wgsl fs_gshow)
/// `under`: every pixel under the glow is this background colour (packed)
fn show_glow(band: &mut [u32], rows: &Range<usize>, fw: usize, g: &GlowPic, under: Option<u32>) {
    let (x0, y0, x1, y1) = g.reach;
    let under = under.map(|bg| [16, 8, 0].map(|shift| ((bg >> shift) & 255) as f32));
    // `over` with the pixel under it known: its channels as floats, once
    let mix = |c: [f32; 3], a: f32, d: [f32; 3]| {
        let keep = 1.0 - a;
        let one = |i: usize, shift: u32| ((c[i] * 255.0 + d[i] * keep + 0.5) as u32).min(255) << shift;
        one(0, 16) | one(1, 8) | one(2, 0)
    };
    // small pixels per frame pixel
    let (kx, ky) = (g.w as f32 / fw as f32, g.h as f32 / g.fh as f32);
    // layered: shadows laid over each other add up to less than their sum,
    // (1 - e^-a) / a. Alpha is 0..1 here, so a table of 256 steps (blended
    // between) stands in for exp() on every pixel.
    let layer_k = |a: f32| (1.0 - (-a).exp()) / a.max(1e-4);
    let table: Vec<f32> = (0..=256).map(|i| if i == 0 { 1.0 } else { layer_k(i as f32 / 256.0) }).collect();
    let k_of = |a: f32| {
        if a >= 1.0 {
            return layer_k(a);
        }
        let f = a * 256.0;
        let i = f as usize;
        table[i] + (table[i + 1] - table[i]) * (f - i as f32)
    };
    let last = g.w as i64 - 1;
    // one frame row's worth of the small picture, already blended up and down
    let mut across = vec![[0.0f32; 4]; g.w];
    for py in y0.max(rows.start)..y1.min(rows.end) {
        let v = (py as f32 + 0.5) * ky - 0.5;
        let (vi, fv) = (v.floor() as i64, v - v.floor());
        let row = |y: i64| y.clamp(0, g.h as i64 - 1) as usize * g.w;
        let (top, low) = (row(vi), row(vi + 1));
        for (x, s) in across.iter_mut().enumerate() {
            let (a, c) = (g.px[top + x], g.px[low + x]);
            *s = [0, 1, 2, 3].map(|k| a[k] + (c[k] - a[k]) * fv);
        }
        let line = &mut band[(py - rows.start) * fw..(py - rows.start + 1) * fw];
        // Between two small pixels' middles the glow is a straight blend, so
        // the row goes in segments: each starts with the blend worked out and
        // then steps it on by a constant per pixel
        let mut px = x0;
        while px < x1 {
            let u = (px as f32 + 0.5) * kx - 0.5;
            // floor(u) without a call to floor(): u is never below -0.5, and a cast cuts towards 0
            let ui = (u + 1.0) as i64 - 1;
            // the first pixel past this segment: where u reaches ui + 1
            let end = ((((ui + 1) as f32 + 0.5) / kx - 0.5).ceil().max(0.0) as usize).clamp(px + 1, x1);
            let (a, b) = (across[ui.clamp(0, last) as usize], across[(ui + 1).clamp(0, last) as usize]);
            // dark at both ends: dark all along (the blend stays exactly 0), nothing to lay
            if a == [0.0; 4] && b == [0.0; 4] {
                px = end;
                continue;
            }
            let fu = u - ui as f32;
            let mut s = [0, 1, 2, 3].map(|k| a[k] + (b[k] - a[k]) * fu);
            let ds = [0, 1, 2, 3].map(|k| (b[k] - a[k]) * kx);
            for dst in &mut line[px..end] {
                let alpha = s[3];
                if alpha > 0.0 {
                    let (c, a) = if g.layered {
                        let k = k_of(alpha);
                        ([s[0] * k, s[1] * k, s[2] * k], (alpha * k).min(1.0))
                    } else {
                        ([s[0], s[1], s[2]], alpha.min(1.0))
                    };
                    match under {
                        // over the background: the same sums as `over`, with its bytes known
                        Some(d) => *dst = mix(c, a, d),
                        None => over(dst, c, a),
                    }
                }
                for (v, d) in s.iter_mut().zip(&ds) {
                    *v += d;
                }
            }
            px = end;
        }
    }
}

/// A filled triangle (corners in CSS px, colour already times alpha) over a band's rows.
/// A pixel is in it when its middle is; a middle exactly on an edge two triangles share goes to one of them only.
fn triangle<P: Blend>(band: &mut [P], rows: &Range<usize>, fw: usize, dpr: f32, t: &[Corner]) {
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
    // Along a row each edge's test is a straight line in x, so the row's inside
    // is one span: worked out first, then only it is visited (a thin slanted
    // triangle's box is mostly outside it). A pixel of slack either side; the
    // exact test below still decides each pixel.
    let span = |y: f32| -> (usize, usize) {
        let (mut lo, mut hi) = (x0 as f32, x1 as f32);
        for (p, q) in [(b, c), (c, a), (a, b)] {
            // edge(p, q, x, y) = e0 + k * x, inside where it is >= 0
            let k = -(q.1 - p.1);
            let e0 = edge(p, q, 0.0, y);
            if k > 0.0 {
                lo = lo.max(-e0 / k - 0.5 - 1.0);
            } else if k < 0.0 {
                hi = hi.min(-e0 / k - 0.5 + 2.0);
            } else if e0 < 0.0 {
                return (0, 0);
            }
        }
        if hi <= lo { (0, 0) } else { (lo.max(x0 as f32) as usize, (hi.max(0.0) as usize).min(x1)) }
    };
    for py in y0..y1 {
        let y = py as f32 + 0.5;
        let line = &mut band[(py - rows.start) * fw..(py - rows.start + 1) * fw];
        let (sx0, sx1) = span(y);
        for (px, dst) in line.iter_mut().enumerate().take(sx1.min(fw)).skip(sx0) {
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
            dst.blend([col[0], col[1], col[2]], col[3]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::FONT_REGULAR;

    /// The CPU's short way (the kept layer over the background laid once, the
    /// rest drawn only where it can reach) draws the same pixels as the long
    /// way (background, every layer, the kept layer over all of it): the
    /// picture tests' stills have no CRT layer, so this is where it's checked
    #[test]
    fn a_ready_background_draws_the_same_pixels() {
        let (w, h) = (900u32, 500u32);
        for dpr in [1.0f32, 1.5] {
            let to = Target { format: wgpu::TextureFormat::Bgra8Unorm, px_w: w, px_h: h, dpr };
            let (cw, ch) = (w as f32 / dpr, h as f32 / dpr);
            let px = 22.0;
            let dims = Dims { w: cw, h: ch, dpr, font_px: px, cw: px * 0.6, ch: px, cols: (cw / (px * 0.6)).ceil() as u32, rows: (ch / px).ceil() as u32, fill: false };
            let sprites = Sprites::new(None, to, dims, "0123456789:#@", FONT_REGULAR, 2000).with_glow(None, to, 6.0);
            // heywajih's CRT layer: scanlines every 3 px and the corners darkened
            let crt = super::super::clock::crt_layer(cw as f64, ch as f64);
            let kept = sprites.keep_triangles(None, &crt);
            let chars: Vec<Sprite> = (0..40).map(|i| sprites.on_grid(8.0 + (i % 20) as f32, 6.0 + (i / 20) as f32, "0123456789:#@".chars().nth(i % 13).unwrap(), [0.3, 0.9, 0.5, 1.0])).collect();
            let shine: Vec<Sprite> = chars[3..9].iter().map(|s| Sprite { col: [0.2, 0.6, 0.3, 0.45], ..*s }).collect();
            // a dot under it all, partly off the left edge
            let dot = [Corner { p: [-4.0, 300.0], col: [0.5, 0.2, 0.9, 1.0] }, Corner { p: [30.0, 290.0], col: [0.5, 0.2, 0.9, 1.0] }, Corner { p: [12.0, 320.0], col: [0.5, 0.2, 0.9, 1.0] }];
            for glow in [&shine[..], &[][..]] {
                let layers = [Layer::Chars(&chars), Layer::Glow(glow), Layer::Chars(&chars[..10]), Layer::Flat(&dot), Layer::KeptFlat(&kept, 0..crt.len() as u32)];
                let mut long = Frame::new(w as usize, h as usize);
                long.px.fill(cpu::pack(0, 0, 0));
                sprites.paint_to(&mut Out::Cpu(&mut long), None, &layers);
                // twice: the second frame uses the background kept from the first
                for _ in 0..2 {
                    let mut short = Frame::new(w as usize, h as usize);
                    sprites.paint_to(&mut Out::Cpu(&mut short), Some([0.0; 3]), &layers);
                    let differ = short.px.iter().zip(&long.px).filter(|(a, b)| a != b).count();
                    assert_eq!(differ, 0, "dpr {dpr}, glow {}: {differ} pixels differ", glow.len());
                }
            }
        }
    }
}
