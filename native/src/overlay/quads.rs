//! Pictures on the graphics card, and laying them over a frame.

use super::draw::Bitmap;
use crate::gpu::{Gpu, shader};

/// A picture as a texture, ready to draw
pub struct Tex {
    pub w: u32,
    pub h: u32,
    bind: wgpu::BindGroup,
}

/// One picture in a frame: where its top-left goes and its size (px of the target), and how strong
pub struct Item<'a> {
    pub tex: &'a Tex,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub alpha: f32,
}

impl<'a> Item<'a> {
    /// A picture at its own size
    pub fn at(tex: &'a Tex, x: f32, y: f32, alpha: f32) -> Item<'a> {
        Item { tex, x: x.round(), y: y.round(), w: tex.w as f32, h: tex.h as f32, alpha }
    }
}

pub struct Quads {
    pipe: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    boxes: wgpu::Buffer,
    /// one black pixel (OLED care's cover)
    pub black: Tex,
}

const MOST: usize = 64;

impl Quads {
    pub fn new(gpu: &Gpu, format: wgpu::TextureFormat) -> Quads {
        let device = gpu.device;
        let module = shader(gpu, "overlay", &[include_str!("../overlay.wgsl")]);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("overlay"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("overlay"), bind_group_layouts: &[Some(&layout)], ..Default::default() });
        let attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4];
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("overlay"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_quad"), compilation_options: Default::default(), buffers: &[Some(wgpu::VertexBufferLayout { array_stride: 32, step_mode: wgpu::VertexStepMode::Instance, attributes: &attrs })] },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_quad"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let boxes = device.create_buffer(&wgpu::BufferDescriptor { label: Some("overlay boxes"), size: (MOST * 32) as u64, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut one = Bitmap::new(1, 1);
        one.px[3] = 1.0;
        let pixel = crate::gpu::data_texture(gpu, 1, 1, wgpu::TextureFormat::Rgba8Unorm, &one.bytes());
        let black = bound(gpu, &layout, &sampler, &pixel.create_view(&Default::default()), 1, 1);
        Quads { pipe, layout, sampler, boxes, black }
    }

    fn bound(&self, gpu: &Gpu, view: &wgpu::TextureView, w: u32, h: u32) -> Tex {
        bound(gpu, &self.layout, &self.sampler, view, w, h)
    }

    /// A picture made on the CPU, as a texture
    pub fn tex(&self, gpu: &Gpu, bitmap: &Bitmap) -> Tex {
        let texture = crate::gpu::data_texture(gpu, bitmap.w as u32, bitmap.h as u32, wgpu::TextureFormat::Rgba8Unorm, &bitmap.bytes());
        self.bound(gpu, &texture.create_view(&Default::default()), bitmap.w as u32, bitmap.h as u32)
    }

    /// A texture a wallpaper can be drawn into (`view`) and then laid into a frame like any picture
    pub fn canvas(&self, gpu: &Gpu, format: wgpu::TextureFormat, w: u32, h: u32) -> (wgpu::TextureView, Tex) {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("the wallpaper's picture"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let tex = self.bound(gpu, &view, w, h);
        (view, tex)
    }

    /// Lay pictures into `target` (w by h px) in order; `clear`: onto black instead of what is there
    pub fn draw(&self, gpu: &Gpu, target: &wgpu::TextureView, w: f32, h: f32, clear: bool, items: &[Item]) {
        let items = &items[..items.len().min(MOST)];
        let mut boxes: Vec<[f32; 8]> = Vec::with_capacity(items.len());
        for it in items {
            // px to clip space: left, top, right, bottom
            boxes.push([it.x / w * 2.0 - 1.0, 1.0 - it.y / h * 2.0, (it.x + it.w) / w * 2.0 - 1.0, 1.0 - (it.y + it.h) / h * 2.0, 1.0, 1.0, 1.0, it.alpha.clamp(0.0, 1.0)]);
        }
        gpu.queue.write_buffer(&self.boxes, 0, bytemuck::cast_slice(&boxes));
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("overlay"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: if clear { wgpu::LoadOp::Clear(wgpu::Color::BLACK) } else { wgpu::LoadOp::Load }, store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipe);
            pass.set_vertex_buffer(0, self.boxes.slice(..));
            for (i, it) in items.iter().enumerate() {
                pass.set_bind_group(0, &it.tex.bind, &[]);
                pass.draw(0..4, i as u32..i as u32 + 1);
            }
        }
        gpu.queue.submit([encoder.finish()]);
    }
}

fn bound(gpu: &Gpu, layout: &wgpu::BindGroupLayout, sampler: &wgpu::Sampler, view: &wgpu::TextureView, w: u32, h: u32) -> Tex {
    let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("overlay picture"),
        layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) }],
    });
    Tex { w, h, bind }
}
