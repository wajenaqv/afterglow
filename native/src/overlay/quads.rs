//! Pictures laid over a frame: on the graphics card as textures, or (the CPU
//! renderer, made without a graphics device) kept as bitmaps and laid over the
//! frame in memory by `cpu::blit`.

use super::draw::Bitmap;
use crate::cpu::{Frame, blit};
use crate::gpu::{Gpu, shader};

/// A picture, ready to draw: a texture, or a bitmap for the CPU
pub struct Tex {
    pub w: u32,
    pub h: u32,
    bind: Option<wgpu::BindGroup>,
    pic: Option<blit::Pic>,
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
    /// None: made for the CPU renderer
    gpu: Option<GpuQuads>,
    /// one black pixel (OLED care's cover)
    pub black: Tex,
}

struct GpuQuads {
    pipe: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    boxes: wgpu::Buffer,
}

const MOST: usize = 64;

impl Quads {
    /// `gpu`: None for the CPU renderer
    pub fn new(gpu: Option<&Gpu>, format: wgpu::TextureFormat) -> Quads {
        let mut one = Bitmap::new(1, 1);
        one.px[3] = 1.0;
        let Some(gpu) = gpu else {
            return Quads { gpu: None, black: Tex { w: 1, h: 1, bind: None, pic: Some(blit::Pic::from_bytes(1, 1, &one.bytes())) } };
        };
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
        let pixel = crate::gpu::data_texture(gpu, 1, 1, wgpu::TextureFormat::Rgba8Unorm, &one.bytes());
        let black = bound(gpu, &layout, &sampler, &pixel.create_view(&Default::default()), 1, 1);
        Quads { gpu: Some(GpuQuads { pipe, layout, sampler, boxes }), black }
    }

    /// A picture made on the CPU, as a texture (or kept as it is, for the CPU renderer)
    pub fn tex(&self, gpu: Option<&Gpu>, bitmap: &Bitmap) -> Tex {
        match (&self.gpu, gpu) {
            (Some(q), Some(gpu)) => {
                let texture = crate::gpu::data_texture(gpu, bitmap.w as u32, bitmap.h as u32, wgpu::TextureFormat::Rgba8Unorm, &bitmap.bytes());
                bound(gpu, &q.layout, &q.sampler, &texture.create_view(&Default::default()), bitmap.w as u32, bitmap.h as u32)
            }
            _ => Tex { w: bitmap.w as u32, h: bitmap.h as u32, bind: None, pic: Some(blit::Pic::from_bytes(bitmap.w, bitmap.h, &bitmap.bytes())) },
        }
    }

    /// A texture a wallpaper can be drawn into (`view`) and then laid into a frame like any picture (graphics card only)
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
        let tex = match &self.gpu {
            Some(q) => bound(gpu, &q.layout, &q.sampler, &view, w, h),
            None => Tex { w, h, bind: None, pic: None },
        };
        (view, tex)
    }

    /// Lay pictures into `target` (w by h px) in order; `clear`: onto black instead of what is there
    pub fn draw(&self, gpu: &Gpu, target: &wgpu::TextureView, w: f32, h: f32, clear: bool, items: &[Item]) {
        let Some(q) = &self.gpu else { return };
        let items = &items[..items.len().min(MOST)];
        let mut boxes: Vec<[f32; 8]> = Vec::with_capacity(items.len());
        for it in items {
            // px to clip space: left, top, right, bottom
            boxes.push([it.x / w * 2.0 - 1.0, 1.0 - it.y / h * 2.0, (it.x + it.w) / w * 2.0 - 1.0, 1.0 - (it.y + it.h) / h * 2.0, 1.0, 1.0, 1.0, it.alpha.clamp(0.0, 1.0)]);
        }
        gpu.queue.write_buffer(&q.boxes, 0, bytemuck::cast_slice(&boxes));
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
            pass.set_pipeline(&q.pipe);
            pass.set_vertex_buffer(0, q.boxes.slice(..));
            for (i, it) in items.iter().enumerate() {
                let Some(bind) = &it.tex.bind else { continue };
                pass.set_bind_group(0, bind, &[]);
                pass.draw(0..4, i as u32..i as u32 + 1);
            }
        }
        gpu.queue.submit([encoder.finish()]);
    }

    /// The same on the CPU: lay the pictures over `frame` in order
    pub fn draw_cpu(&self, frame: &mut Frame, items: &[Item]) {
        for it in items.iter().take(MOST) {
            if let Some(pic) = &it.tex.pic {
                blit::over(frame, pic, it.x, it.y, it.w, it.h, it.alpha);
            }
        }
    }
}

fn bound(gpu: &Gpu, layout: &wgpu::BindGroupLayout, sampler: &wgpu::Sampler, view: &wgpu::TextureView, w: u32, h: u32) -> Tex {
    let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("overlay picture"),
        layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) }],
    });
    Tex { w, h, bind: Some(bind), pic: None }
}
