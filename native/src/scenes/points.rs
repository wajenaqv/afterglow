//! Points of light that add up (src/wallpapers/points-gl.js), shared by the
//! attractor and silk: the scene's vertex shader places and colours every
//! point, their light is added into a cell-sized texture, lightly blurred and
//! turned into characters.

use super::Target;
use super::impossible::FINE;
use super::night::{self, Flags};
use crate::gpu::{Dims, Gpu, HALF, Layers, shader};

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

pub struct Points {
    pub layers: Layers,
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    numbers: wgpu::Buffer,
    acc: wgpu::TextureView,
    ink: Ink,
    most: usize,
}

impl Points {
    /// `vs`: the scene's vertex shader (`vs_point`); `most`: how many draws a frame at most
    pub fn new(gpu: &Gpu, to: Target, name: &str, soft: bool, vs: &str, ink: Ink, most: usize) -> Points {
        let dims = Dims::new(to.px_w, to.px_h, to.dpr, FINE);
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
        let layers = night::lit(gpu, to, name, FINE, GLYPHS, Flags { direct: true, soft, crt: false, fill: false }, include_str!("../pointsink.wgsl"), vec![acc.clone()], &[(3, 1)]);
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
        Points { layers, pipeline, bind, numbers, acc, ink, most }
    }

    /// A cell's width and height in screen heights
    pub fn cell(&self) -> (f32, f32) {
        let d = self.layers.dims;
        (d.cw / d.h, d.ch / d.h)
    }

    /// Draw a frame: each draw is how many points and their numbers (x[1..], x[0] is filled in here)
    pub fn draw(&mut self, gpu: &Gpu, target: &wgpu::TextureView, t: f32, draws: &[(u32, Vec<[f32; 4]>)]) {
        let d = self.layers.dims;
        let draws = &draws[..draws.len().min(self.most)];
        let mut block = vec![0f32; SLOT / 4 * draws.len()];
        for (k, (_, x)) in draws.iter().enumerate() {
            let at = k * SLOT / 4;
            block[at..at + 4].copy_from_slice(&[d.cw / d.h, d.ch / d.h, d.cols as f32, d.rows as f32]);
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
        let i = self.ink;
        self.layers.draw(gpu, target, t, 0.0, 0.0, &[[i.w, i.k, i.e, i.g], [i.speck, i.white, 0.0, 0.0]]);
    }
}
