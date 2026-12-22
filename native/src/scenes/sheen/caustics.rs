//! Caustics: sunlight on the floor of a pool, gathered by the waves into a slow
//! net of bright lines. Its light is a mesh drawn before the sheen renderer's
//! passes (caustics_net.wgsl); caustics.wgsl colours it. The CPU version is
//! cpu/caustics.rs. The clouds are in the shaders, the breeze starts here
//! (`gust`): both come from the clock alone.

use super::{Out, SIZE, STROKES, Setup, cpu, make_cpu, rgb};
use crate::gpu::{CELLS, Dims, FULL, FontSize, Gpu, HALF, Layers, PassSpec, shader};
use crate::noise::{hash3, smooth};
use crate::scenes::{Look, Opts, Painter, Target};
use std::f64::consts::{PI, TAU};

/// The net's waves
pub const WAVES: usize = 14;
/// The breeze's ripples, and as many again for the shimmer
pub const RIPPLES: usize = 5;
/// Reactions at once
const MAX: usize = 8;
/// Corners of the mesh per screen height
const MESH: f32 = 190.0;
/// How far past the screen's edges light can come from, screen heights
const MARGIN: f32 = 0.12;
/// Texels of light per character cell, each way
const FINE: u32 = 4;
/// Seconds from one breeze to the next, and how long one takes to cross
const BREEZE_EVERY: f64 = 75.0;
const BREEZE_CROSS: f64 = 18.0;

/// How strong the breeze is at `e` from the middle of its patch: steep in
/// front, trailing off behind, with a ragged edge (cpu/caustics.rs has the same)
const BREEZE: &str = "
fn breeze(e: vec2f, gust: vec4f) -> f32 {
  if (gust.w <= 0.0) {
    return 0.0;
  }
  let way = vec2f(cos(gust.z), sin(gust.z));
  let b = dot(e, vec2f(-way.y, way.x));
  let a = dot(e, way) + 0.07 * sin(9.0 * b + 2.0 * gust.z) + 0.04 * sin(21.0 * b);
  let p = a / select(0.46, 0.16, a > 0.0);
  let q = b / 0.55;
  return gust.w * exp(-p * p - q * q);
}
";

/// On a tall screen the net and its characters are sized by the width, or they come out huge
fn scale(w: f32, h: f32) -> f32 {
    if w < h { 0.62 } else { 1.0 }
}
fn size(to: Target) -> FontSize {
    FontSize { rows: SIZE.rows / scale(to.px_w as f32, to.px_h as f32), ..SIZE }
}

/// The mesh of light: its first corner, the step to the next (screen heights), and how many corners each way
pub struct Mesh {
    pub from: [f32; 2],
    pub step: f32,
    pub corners: [usize; 2],
}
pub fn mesh(d: &Dims) -> Mesh {
    let step = scale(d.w, d.h) / MESH;
    let count = |len: f32| ((len + 2.0 * MARGIN) / step).ceil() as usize + 1;
    Mesh { from: [-MARGIN; 2], step, corners: [count(d.w / d.h), count(1.0)] }
}

/// The waves this moment, each its wavenumber (x, y), how far it pushes the
/// light and its phase: the net's, the faint net's underneath (the same waves
/// at other phases), the breeze's ripples, then the shimmer's
fn waves(d: &Dims, t: f64, way: f64) -> Vec<[f32; 4]> {
    let tall = scale(d.w, d.h) as f64;
    let mut out = vec![[0.0; 4]; 2 * WAVES + 2 * RIPPLES];
    for i in 0..WAVES {
        let n = i as f64;
        // spread round every way, none lined up
        let turn = n * 2.399963 + 0.5;
        let k = TAU / (tall * (0.085 + 0.17 * ((n * 0.618034 + 0.13) % 1.0)));
        // long waves run faster, as on water
        let run = 0.1 * k.sqrt() * t;
        let start = (n * 1.7) % TAU;
        let at = |phase: f64| [k * turn.cos(), k * turn.sin(), 0.38 / k, (phase - run).rem_euclid(TAU)].map(|v| v as f32);
        out[i] = at(start);
        out[WAVES + i] = at(start * 2.37);
    }
    for i in 0..RIPPLES {
        let turn = way + 0.45 * (i as f64 - 2.0);
        let k = (34.0 + 9.0 * ((i * 3) % 5) as f64) / tall;
        let phase = 2.1 * i as f64 - 0.32 * k.sqrt() * t;
        out[2 * WAVES + i] = [k * turn.cos(), k * turn.sin(), 0.7 / k, phase.rem_euclid(TAU)].map(|v| v as f32);
    }
    // from every side, about two seconds a ripple
    for i in 0..RIPPLES {
        let turn = 1.2566 * i as f64 + 0.4;
        let k = (38.0 + 7.0 * ((i * 2) % 5) as f64) / tall;
        let phase = 1.9 * i as f64 - 0.42 * k.sqrt() * t;
        out[2 * WAVES + RIPPLES + i] = [k * turn.cos(), k * turn.sin(), 0.22 / k, phase.rem_euclid(TAU)].map(|v| v as f32);
    }
    out
}

/// The breeze this moment: where its patch is, which way it blows (radians), how strong it is
fn gust(t: f64, aspect: f64) -> [f64; 4] {
    let n = (t / BREEZE_EVERY).floor();
    let dice = |k: i32| hash3(n as i32, k, 31) as f64;
    let u = (t - n * BREEZE_EVERY - (BREEZE_EVERY - BREEZE_CROSS) * dice(1)) / BREEZE_CROSS;
    if u <= 0.0 || u >= 1.0 {
        return [0.0; 4];
    }
    let way = if dice(2) < 0.5 { 0.0 } else { PI } + 0.7 * (dice(3) - 0.5);
    let along = (2.0 * u - 1.0) * (0.5 * aspect + 0.45);
    let strong = smooth(0.0, 0.15, u as f32) * (1.0 - smooth(0.85, 1.0, u as f32));
    [0.5 * aspect + way.cos() * along, 0.5 + 0.3 * (dice(4) - 0.5) + way.sin() * along, way, strong as f64]
}

/// Where the apps' light gathers: shares of the width and height. Returns screen heights.
const SPOTS: [[f32; 2]; 8] = [[0.46, 0.36], [0.76, 0.62], [0.42, 0.72], [0.82, 0.3], [0.6, 0.84], [0.62, 0.2], [0.9, 0.48], [0.3, 0.52]];
fn spot(i: usize, aspect: f32) -> [f32; 2] {
    let s = SPOTS[i % SPOTS.len()];
    [s[0] * aspect, s[1]]
}

fn frame(d: &Dims, look: &Look, set: &Setup) -> Out {
    let (apps, now) = (look.apps, look.now);
    let aspect = d.w / d.h;
    let mut o = Out { flash: apps.flash(now), ..Default::default() };
    let g = gust(look.t, aspect as f64);
    o.p[0] = g.map(|v| v as f32);
    o.p[1] = rgb(set.colours[0]);
    o.p[2] = rgb(set.colours[1]);
    o.p[3] = rgb(set.colours[2]);
    o.water = waves(d, look.t, g[2]);
    // a waiting app: a swell that gathers the light under it into a knot
    for w in &apps.waiting {
        let s = spot(w.i, aspect);
        o.add(MAX, [s[0], s[1], 0.0, smooth(0.0, 2.5, (now - w.born) as f32)], w.colour, apps.lit(w, now).min(1.0));
    }
    for l in &apps.leaving {
        let (s, left) = (spot(l.i, aspect), apps.left(l, now));
        o.add(MAX, [s[0], s[1], 0.0, smooth(0.0, 1.0, left)], l.colour, left);
    }
    // a message: a drop, its ripple running outwards
    for m in &apps.messages {
        let (s, glow) = (spot(m.i, aspect), apps.glow(m, now));
        o.add(MAX, [s[0], s[1], 0.02 + 0.1 * (now - m.t0) as f32, glow], m.colour, glow.min(1.0));
    }
    if let Some((x, y)) = look.cursor {
        let (x, y) = (x / d.h, y / d.h);
        o.over = apps.waiting.iter().find(|w| {
            let s = spot(w.i, aspect);
            (x - s[0]).hypot(y - s[1]) < 0.08
        }).map(|w| w.source.clone());
    }
    o
}

/// The palettes (palettes.js CAUSTICS): the light where it is thin, on the lines, at their brightest
fn setup(opts: &Opts) -> Setup {
    let c = |r: u8, g: u8, b: u8| [r, g, b].map(|v| v as f32 / 255.0);
    let colours = match opts.get("tint").map_or("natural", String::as_str) {
        "pool" => [c(10, 92, 128), c(92, 214, 222), c(255, 244, 214)],
        "cool" => [c(22, 58, 150), c(96, 164, 255), c(226, 240, 255)],
        "warm" => [c(134, 48, 22), c(255, 158, 72), c(255, 238, 200)],
        "grey" => [c(66, 70, 80), c(176, 182, 194), c(248, 249, 252)],
        "green" => [c(8, 96, 70), c(51, 255, 153), c(218, 255, 236)],
        _ => [c(18, 58, 104), c(150, 186, 214), c(250, 250, 255)],
    };
    Setup { colours, ..Default::default() }
}

/// ?tint=natural|pool|cool|warm|grey|green
pub fn caustics(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    let dims = Dims::new(to.px_w, to.px_h, to.dpr, size(to));
    let net = Net::new(gpu, &dims);
    let parts = [include_str!("../../common.wgsl"), include_str!("../../sheen.wgsl"), BREEZE, include_str!("../caustics.wgsl")];
    // the sheen renderer's textures, then the light averaged to cells (4) and the light itself (5)
    let layers = Layers::new(gpu, to.format, dims, "caustics", &parts, STROKES, &[CELLS; 5], vec![net.fine.clone()], PASSES, 32);
    Box::new(Caustics { layers, net, setup: setup(opts) })
}
pub fn caustics_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    make_cpu(to, size(to), STROKES, frame, setup(opts), cpu::caustics::SCENE)
}

const PASSES: &[PassSpec] = &[
    PassSpec { entry: "fs_net", uniform: false, out: &[4], ins: &[(7, 5)], atlas: None, sampler: None },
    PassSpec { entry: "fs_light", uniform: true, out: &[0, 1, 2], ins: &[(8, 4)], atlas: None, sampler: None },
    PassSpec { entry: "fs_blur", uniform: false, out: &[3], ins: &[(1, 1)], atlas: None, sampler: None },
    PassSpec { entry: "fs_screen", uniform: true, out: &[], ins: &[(2, 0), (3, 3), (4, 2)], atlas: Some(5), sampler: Some(6) },
];

struct Caustics {
    layers: Layers,
    net: Net,
    setup: Setup,
}

impl Painter for Caustics {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        let out = frame(&self.layers.dims, look, &self.setup);
        self.net.draw(gpu, look.t as f32, &out);
        self.layers.draw(gpu, target, look.t as f32, out.flash, out.at.len() as f32, &super::block(&out));
        out.over
    }
}

/// The mesh of light on the graphics card
struct Net {
    /// what stays the same: caustics_net.wgsl `Water` up to `texel`
    fixed: [f32; 10],
    corners: [u32; 2],
    numbers: wgpu::Buffer,
    bend: Stage,
    mesh: Stage,
    /// the light as it lands, FINE texels a cell each way
    fine: wgpu::TextureView,
}
struct Stage {
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    into: wgpu::TextureView,
}

/// `Water` in numbers: 12, the breeze, 8 reactions, the waves
const WATER: usize = 12 + 4 + 4 * MAX + 4 * (2 * WAVES + 2 * RIPPLES);

impl Net {
    fn new(gpu: &Gpu, d: &Dims) -> Net {
        let m = mesh(d);
        let corners = m.corners.map(|v| v as u32);
        let (w, h) = (d.cols * FINE, d.rows * FINE);
        let floor = [d.cols as f32 * d.cw / d.h, d.rows as f32 * d.ch / d.h];
        let fixed = [m.from[0], m.from[1], m.step, m.step, corners[0] as f32, corners[1] as f32, floor[0], floor[1], floor[0] / w as f32, floor[1] / h as f32];
        let texture = |width, height, format| {
            let made = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("caustics"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            made.create_view(&Default::default())
        };
        let (pushed, fine) = (texture(corners[0], corners[1], FULL), texture(w, h, HALF));
        let numbers = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("caustics water"), size: (WATER * 4) as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let module = shader(gpu, "caustics net", &[include_str!("../../common.wgsl"), BREEZE, include_str!("../caustics_net.wgsl")]);
        let stage = |vertex: &str, fragment: &str, topology, format, blend, reads: Option<&wgpu::TextureView>, into: &wgpu::TextureView| {
            let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fragment),
                layout: None,
                vertex: wgpu::VertexState { module: &module, entry_point: Some(vertex), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(fragment), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })] }),
                primitive: wgpu::PrimitiveState { topology, ..Default::default() },
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            });
            let mut entries = vec![wgpu::BindGroupEntry { binding: 0, resource: numbers.as_entire_binding() }];
            if let Some(view) = reads {
                entries.push(wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(view) });
            }
            let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(fragment), layout: &pipeline.get_bind_group_layout(0), entries: &entries });
            Stage { pipeline, bind, into: into.clone() }
        };
        let add = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
        let bend = stage("vs", "fs_bend", wgpu::PrimitiveTopology::TriangleList, FULL, None, None, &pushed);
        let mesh = stage("vs_mesh", "fs_mesh", wgpu::PrimitiveTopology::TriangleStrip, HALF, Some(wgpu::BlendState { color: add, alpha: add }), Some(&pushed), &fine);
        Net { fixed, corners, numbers, bend, mesh, fine }
    }

    fn draw(&self, gpu: &Gpu, t: f32, out: &Out) {
        let mut block = [0f32; WATER];
        block[..10].copy_from_slice(&self.fixed);
        block[10] = out.at.len() as f32;
        block[11] = t;
        block[12..16].copy_from_slice(&out.p[0]);
        block[16..16 + 4 * out.at.len()].copy_from_slice(bytemuck::cast_slice(&out.at));
        block[16 + 4 * MAX..].copy_from_slice(bytemuck::cast_slice(&out.water));
        gpu.queue.write_buffer(&self.numbers, 0, bytemuck::cast_slice(&block));
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        // the mesh: a strip a row, each drawn four times (red, green, blue, the faint net)
        for (stage, points, copies) in [(&self.bend, 3, 1), (&self.mesh, 2 * self.corners[0], 4 * (self.corners[1] - 1))] {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &stage.into,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&stage.pipeline);
            pass.set_bind_group(0, &stage.bind, &[]);
            pass.draw(0..points, 0..copies);
        }
        gpu.queue.submit([encoder.finish()]);
    }
}
