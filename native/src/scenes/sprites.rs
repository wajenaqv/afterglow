//! Characters drawn at their true positions instead of on the grid, and plain
//! coloured triangles, laid over each other in the order asked for (what a
//! canvas 2D wallpaper does with fillText and fill). Star trails is drawn with it.

use super::Target;
use crate::gpu::{Dims, Gpu, INK, build_atlas_in, ink_centre, shader};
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
    KeptChars(&'a wgpu::Buffer, Range<u32>),
    KeptFlat(&'a wgpu::Buffer, Range<u32>),
}

pub struct Sprites {
    pub dims: Dims,
    glyphs: Vec<char>,
    /// where each glyph's ink is centred in its cell, CSS px
    centres: Vec<(f32, f32)>,
    sprite_pipe: wgpu::RenderPipeline,
    flat_pipe: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    live: wgpu::Buffer,
    live_flat: wgpu::Buffer,
    most: usize,
    most_flat: usize,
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

impl Sprites {
    /// `most`: how many characters a frame draws at most
    pub fn new(gpu: &Gpu, to: Target, dims: Dims, glyphs: &str, font: &[u8], most: usize) -> Sprites {
        let device = gpu.device;
        let module = shader(gpu, "sprites", &[include_str!("../common.wgsl"), include_str!("../sprites.wgsl")]);
        let (atlas, slot) = build_atlas_in(gpu, &dims, glyphs, font);
        // Chrome's lift of bright text is a little weaker on big characters than on
        // the small ones the ink numbers were tuned on (measured on the clock, 21 px)
        let bright = INK[1] + 0.085 * ((dims.font_px * dims.dpr - 8.0) / 13.0).clamp(0.0, 1.0);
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
        let most_flat = 6000;
        let live_flat = device.create_buffer(&wgpu::BufferDescriptor { label: Some("live triangles"), size: (most_flat * 24) as u64, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let centres = glyphs.chars().map(|c| ink_centre(&dims, c, font)).map(|(x, y)| (x / dims.dpr, y / dims.dpr)).collect();
        Sprites { dims, glyphs: glyphs.chars().collect(), centres, sprite_pipe, flat_pipe, bind, live, live_flat, most, most_flat, glow, module, layout }
    }

    /// Give it a glow, blurred like a canvas shadowBlur (or a text-shadow) of `blur` CSS px
    pub fn with_glow(self, gpu: &Gpu, to: Target, blur: f32) -> Sprites {
        self.with_glow_as(gpu, to, blur, false)
    }
    /// `layered`: each character's shadow laid over the last (a canvas's shadowBlur), not their sum
    pub fn with_glow_as(mut self, gpu: &Gpu, to: Target, blur: f32, layered: bool) -> Sprites {
        let device = gpu.device;
        // a blur of B px is a gaussian of sigma B / 2; drawn smaller so that is 2 to 3 of its pixels
        let sigma = blur / 2.0;
        let shrink = (sigma / 2.5).ceil().max(1.0);
        let (w, h) = (((self.dims.w / shrink).ceil() as u32).max(1), ((self.dims.h / shrink).ceil() as u32).max(1));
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
            let numbers = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("glow"), contents: bytemuck::cast_slice(&[dir[0], dir[1], sigma / shrink, if layered { -1.0 } else { 1.0 }]), usage: wgpu::BufferUsages::UNIFORM });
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

    /// Buffers for things that never change (drawn as kept layers)
    pub fn keep_sprites(&self, gpu: &Gpu, sprites: &[Sprite]) -> wgpu::Buffer {
        gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("kept sprites"), contents: bytemuck::cast_slice(sprites), usage: wgpu::BufferUsages::VERTEX })
    }
    pub fn keep_triangles(&self, gpu: &Gpu, corners: &[Corner]) -> wgpu::Buffer {
        gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("kept triangles"), contents: bytemuck::cast_slice(corners), usage: wgpu::BufferUsages::VERTEX })
    }

    /// A frame: the background (none: over what is there), then the layers in order
    pub fn paint(&self, gpu: &Gpu, target: &wgpu::TextureView, bg: Option<[f64; 3]>, layers: &[Layer]) {
        // this frame's characters and triangles go to the graphics card in one piece each
        let (mut chars, mut flat): (Vec<Sprite>, Vec<Corner>) = (Vec::new(), Vec::new());
        let mut ranges = Vec::new();
        let mut glow_range = None;
        for layer in layers {
            let range = match layer {
                Layer::Chars(c) | Layer::Glow(c) => {
                    let room = self.most.saturating_sub(chars.len());
                    chars.extend_from_slice(&c[..c.len().min(room)]);
                    (chars.len() - c.len().min(room)) as u32..chars.len() as u32
                }
                Layer::Flat(f) => {
                    let room = self.most_flat.saturating_sub(flat.len());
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
                    Layer::KeptChars(buffer, _) => {
                        pass.set_pipeline(&self.sprite_pipe);
                        pass.set_vertex_buffer(0, buffer.slice(..));
                        pass.draw(0..4, range);
                    }
                    Layer::Flat(_) => {
                        pass.set_pipeline(&self.flat_pipe);
                        pass.set_vertex_buffer(0, self.live_flat.slice(..));
                        pass.draw(range, 0..1);
                    }
                    Layer::KeptFlat(buffer, _) => {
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
