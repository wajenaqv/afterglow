//! Jellyfish and big jellyfish (src/wallpapers/jellyfish.js, jellyfish-gl.js):
//! glowing, see-through jellyfish drifting up through dark water.
//!
//! Every surface point ADDS its light to the character cell it lands in, so
//! overlapping parts glow brighter. Each sample is a point the graphics card
//! places (jelly.wgsl); this file only sends a dozen numbers per jelly each
//! frame, and keeps the reactions: a message makes one jelly contract and glow
//! in the app's colour; each waiting app lights one jelly (a lantern) until
//! the cursor rests on it; more waiting means more jellies; a flash excites all.

mod cpu;

use super::night::{Flags, Grid};
use super::{Device, Look, Opts, Out, Painter, Target};
use crate::apps::Fresh;
use crate::cpu::Frame;
use crate::gpu::{Dims, FontSize, Gpu, HALF, Layers, PassSpec, TexSpec, shader};
use crate::noise::{Seeded, hash};
use std::f64::consts::PI;
use wgpu::util::DeviceExt;

type Rgb = [f64; 3];

/// A jelly's colours: bell, its glowing gonads, its tentacles (0..255)
#[derive(Clone, Copy)]
struct Hue {
    bell: Rgb,
    glow: Rgb,
    tent: Rgb,
}
const fn hue(bell: Rgb, glow: Rgb, tent: Rgb) -> Hue {
    Hue { bell, glow, tent }
}
struct Tint {
    hues: &'static [Hue],
    /// the colour of distance under water; the drifting particles
    deep: Rgb,
    snow: Rgb,
}
// palettes.js TINTS
const NATURAL: Tint = Tint {
    hues: &[
        hue([255.0, 120.0, 205.0], [255.0, 70.0, 170.0], [255.0, 160.0, 220.0]), // pink
        hue([170.0, 130.0, 255.0], [140.0, 90.0, 255.0], [200.0, 170.0, 255.0]), // violet
        hue([90.0, 225.0, 255.0], [40.0, 190.0, 255.0], [150.0, 240.0, 255.0]),  // cyan
        hue([255.0, 170.0, 120.0], [255.0, 120.0, 70.0], [255.0, 200.0, 160.0]), // peach
        hue([255.0, 215.0, 100.0], [255.0, 180.0, 40.0], [255.0, 230.0, 150.0]), // gold
        hue([120.0, 255.0, 200.0], [60.0, 240.0, 170.0], [170.0, 255.0, 220.0]), // mint
    ],
    deep: [50.0, 105.0, 175.0],
    snow: [150.0, 180.0, 210.0],
};
const COOL: Tint = Tint {
    hues: &[
        hue([90.0, 225.0, 255.0], [40.0, 190.0, 255.0], [150.0, 240.0, 255.0]),   // cyan
        hue([110.0, 160.0, 255.0], [60.0, 110.0, 255.0], [160.0, 195.0, 255.0]),  // blue
        hue([120.0, 255.0, 220.0], [50.0, 230.0, 190.0], [170.0, 255.0, 230.0]),  // aqua
        hue([150.0, 140.0, 255.0], [110.0, 90.0, 255.0], [190.0, 180.0, 255.0]),  // blue-violet
        hue([80.0, 210.0, 200.0], [30.0, 180.0, 175.0], [140.0, 230.0, 220.0]),   // teal
        hue([170.0, 220.0, 255.0], [120.0, 190.0, 255.0], [205.0, 235.0, 255.0]), // ice
    ],
    deep: [35.0, 85.0, 170.0],
    snow: [140.0, 185.0, 225.0],
};
const GREY: Tint = Tint {
    hues: &[
        hue([235.0, 240.0, 248.0], [255.0, 255.0, 255.0], [210.0, 215.0, 225.0]), // pearl
        hue([185.0, 192.0, 205.0], [230.0, 235.0, 245.0], [165.0, 172.0, 185.0]), // silver
        hue([215.0, 215.0, 215.0], [245.0, 245.0, 245.0], [180.0, 180.0, 180.0]), // light grey
        hue([160.0, 165.0, 175.0], [210.0, 215.0, 225.0], [140.0, 145.0, 155.0]), // slate
        hue([245.0, 242.0, 235.0], [255.0, 255.0, 250.0], [215.0, 212.0, 205.0]), // warm white
    ],
    deep: [70.0, 74.0, 82.0],
    snow: [170.0, 175.0, 185.0],
};
const WARM: Tint = Tint {
    hues: &[
        hue([255.0, 130.0, 120.0], [255.0, 80.0, 70.0], [255.0, 170.0, 160.0]),  // coral
        hue([255.0, 120.0, 180.0], [255.0, 70.0, 140.0], [255.0, 165.0, 205.0]), // rose
        hue([255.0, 170.0, 120.0], [255.0, 120.0, 70.0], [255.0, 200.0, 160.0]), // peach
        hue([255.0, 215.0, 100.0], [255.0, 180.0, 40.0], [255.0, 230.0, 150.0]), // gold
        hue([255.0, 150.0, 70.0], [255.0, 110.0, 30.0], [255.0, 190.0, 130.0]),  // amber
        hue([255.0, 105.0, 150.0], [240.0, 60.0, 110.0], [255.0, 150.0, 185.0]), // raspberry
    ],
    deep: [120.0, 55.0, 70.0],
    snow: [220.0, 175.0, 160.0],
};

// Sampling detail 0.5: about 4 light samples per character cell
const DETAIL: f64 = 0.5;
const LINE_STEP: f64 = 0.03 / DETAIL; // units between samples down arms and tentacles
fn bell_step() -> f64 {
    0.03 / DETAIL.sqrt() // radians between bell rings
}
fn bell_ring() -> f64 {
    70.0 * DETAIL.sqrt() // samples per unit of ring length
}
const TH_MAX: f64 = 1.3;
const PUSH: f64 = 0.35; // units per pulse
const CAM_DIST: f64 = 70.0;
const PITCH: f64 = 0.22; // looking down a little, into the bells
const MAX_JELLIES: usize = 10;
/// One block of numbers per draw (the snow, then each jelly), each at a multiple of this
const SLOT: usize = 256;

struct Lantern {
    source: String,
    rgb: Rgb,
}

struct Jelly {
    xf: f64,
    z: f64,
    yf: f64,
    r: f64,
    period: f64,
    phase: f64,
    speed: f64,
    tilt: f64,
    hue: usize,
    tentacles: usize,
    seed: i32,
    /// drifts in as things wait
    extra: bool,
    presence: f64,
    /// the big jellyfish stays where it is, and doesn't sway
    fixed_y: Option<f64>,
    // reactions and hover
    glow_amt: f64,
    glow_tau: f64,
    glow_rgb: Option<Rgb>,
    excite: f64,
    stir: f64,
    lanterns: Vec<Lantern>,
    lantern_amt: f64,
    last_lantern: Option<Rgb>,
    drain: f64,
    over_since: Option<f64>,
    pulsed_at: i64,
    /// where its bell is on screen: x, y, radius (px)
    screen: Option<(f64, f64, f64)>,
    /// its samples (`template`), 5 numbers each
    samples: Vec<f32>,
}

/// What the shader needs of one jelly this frame (jellyfish.js jellyState)
struct State {
    p: f64,
    push: f64,
    y: f64,
    fade: f64,
    cx: f64,
    cz: f64,
    r: f64,
    hb: f64,
    flash: f64,
    jr: f64,
    col: Hue,
}

/// The graphics card's side: the samples as vertex buffers, the pipeline that adds their light up, the glow and characters
struct GpuJelly {
    layers: Layers,
    points: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    numbers: wgpu::Buffer,
    light: wgpu::TextureView,
    tent: wgpu::TextureView,
    snow: Option<(wgpu::Buffer, u32)>,
    /// each jelly's samples
    verts: Vec<Option<(wgpu::Buffer, u32)>>,
}

/// How the jellies get drawn
enum Draws {
    Gpu(Box<GpuJelly>),
    /// the same in Rust (jellyfish/cpu.rs): the light per cell, then characters in a grid
    Cpu(Grid, cpu::Light),
}

struct Jellyfish {
    dims: Dims,
    draws: Draws,
    /// the marine snow's samples, 5 numbers each
    snow: Vec<f32>,
    tint: &'static Tint,
    size: f64,
    scramble: bool,
    /// the big jellyfish: one jelly, in a hue of its own
    hero: bool,
    jellies: Vec<Jelly>,
    /// how many of the usual jellies there are (the rest are extras)
    count: usize,
    clock: f64,
    lantern_check: f64,
    pulse_clock: i64,
    fresh: Fresh,
    last: Option<f64>,
    last_flash: f64,
    /// a small random generator for where lanterns and pulses land
    dice: u64,
}

fn pulse(t: f64, period: f64, phase: f64) -> f64 {
    let u = ((t + phase) / period).rem_euclid(1.0);
    if u < 0.3 { ((u / 0.3) * (PI / 2.0)).sin() } else { (((u - 0.3) / 0.7) * (PI / 2.0)).cos().powi(2) }
}
/// The push from each contraction, in cycles: eases in over the contraction, so the jelly glides up
fn push_of(j: &Jelly, t: f64) -> f64 {
    let c = (t + j.phase) / j.period;
    let f = ((c - c.floor()) / 0.45).min(1.0);
    c.floor() + f * f * (3.0 - 2.0 * f)
}

/// The fixed sample parameters of one jelly: a point per sample as [p0, p1, p2, p3, kind]
fn template(j: &Jelly, size: f64) -> Vec<f32> {
    let mut out: Vec<f32> = Vec::new();
    let jr = j.r * size;
    let mut th = 0.02;
    while th <= TH_MAX {
        // bell rings at their largest; the shader skips samples a contracted ring doesn't have
        let ring = (th.sin() * jr * bell_ring() + 0.5).floor().max(10.0) as usize;
        for i in 0..ring {
            out.extend([th as f32, i as f32, 0.0, 0.0, 0.0]);
        }
        th += bell_step();
    }
    let arm_len = 1.6 * jr;
    for a in 0..4 {
        let mut s = 0.0;
        while s < arm_len {
            let mut u = -1.0;
            while u <= 1.0 {
                out.extend([a as f32, s as f32, u as f32, arm_len as f32, 1.0]);
                u += 0.5;
            }
            s += LINE_STEP;
        }
    }
    for i in 0..j.tentacles {
        let len = (2.2 + hash(j.seed, i as i32, 0) * 2.2) * jr;
        let mut s = 0.0;
        while s < len {
            out.extend([i as f32, s as f32, len as f32, 0.0, 2.0]);
            s += LINE_STEP;
        }
    }
    out
}

fn points(gpu: &Gpu, data: &[f32]) -> Option<(wgpu::Buffer, u32)> {
    if data.is_empty() {
        return None;
    }
    let buffer = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("jelly samples"), contents: bytemuck::cast_slice(data), usage: wgpu::BufferUsages::VERTEX });
    Some((buffer, (data.len() / 5) as u32))
}

pub fn jellyfish(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    make(Some(gpu), to, opts, false)
}
pub fn big_jellyfish(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    make(Some(gpu), to, opts, true)
}
pub fn jellyfish_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(make(None, to, opts, false))
}
pub fn big_jellyfish_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(make(None, to, opts, true))
}

fn make(gpu: Device, to: Target, opts: &Opts, hero: bool) -> Box<dyn Painter> {
    let num = |key: &str, default: f64, lo: f64, hi: f64| opts.get(key).and_then(|v| v.parse::<f64>().ok()).map_or(default, |v| v.clamp(lo, hi));
    let tint: &'static Tint = match opts.get("tint").map(String::as_str) {
        Some("cool") => &COOL,
        Some("grey") => &GREY,
        Some("warm") => &WARM,
        _ => &NATURAL,
    };
    let size = num("size", 1.0, 0.3, 2.5);
    let dims = Dims::new(to.px_w, to.px_h, to.dpr, FontSize { rows: 105.0, min: 6.0, max: 12.0, line: 1.02 }.free_in_still(opts));
    let aspect = (dims.w / dims.h) as f64;
    // wider screens get more jellyfish (about 7 at 16:9, 9 on ultrawide, 5 on a square window)
    let count = if hero { 1 } else { num("count", (2.5 + 2.5 * aspect + 0.5).floor().clamp(4.0, 10.0), 1.0, 10.0).round() as usize };
    let blank = |extra: bool| Jelly {
        xf: 0.0,
        z: 0.0,
        yf: 0.0,
        r: 1.0,
        period: 3.0,
        phase: 0.0,
        speed: 0.2,
        tilt: 0.0,
        hue: 0,
        tentacles: 8,
        seed: 0,
        extra,
        presence: if extra { 0.0 } else { 1.0 },
        fixed_y: None,
        glow_amt: 0.0,
        glow_tau: 1.0,
        glow_rgb: None,
        excite: 0.0,
        stir: 0.0,
        lanterns: Vec::new(),
        lantern_amt: 0.0,
        last_lantern: None,
        drain: 0.0,
        over_since: None,
        pulsed_at: -1,
        screen: None,
        samples: Vec::new(),
    };
    // Spread evenly across the width, at staggered heights, so they don't bunch up
    let mut random = Seeded::new(4242);
    let mut jellies: Vec<Jelly> = (0..count)
        .map(|i| {
            let mut j = blank(false);
            j.xf = -1.0 + 2.0 * (i as f64 + 0.5) / count as f64 + (random.next() - 0.5) * (0.8 / count as f64);
            j.z = (random.next() * 2.0 - 1.0) * 3.0;
            j.yf = (i as f64 * 0.618) % 1.0;
            j.r = 1.3 + random.next() * 1.5; // bell radius, up to ~2.8
            j.period = 2.6 + random.next() * 1.6; // seconds per pulse
            j.phase = random.next() * 10.0;
            j.speed = 0.18 + random.next() * 0.14; // drift upward, units per second
            j.tilt = (random.next() - 0.5) * 0.5;
            j.hue = i % tint.hues.len();
            j.tentacles = 8 + (random.next() * 6.0).floor() as usize;
            j.seed = i as i32 * 97;
            j
        })
        .collect();
    // the dice: clock-seeded live; fixed for stills and tests (`still`, or `seed=n`), so two runs match
    let fixed = opts.get("seed").and_then(|s| s.parse::<u64>().ok()).or(opts.contains_key("still").then_some(1));
    let mut dice = fixed.unwrap_or_else(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64)) | 1;
    if hero {
        // One big jelly, standing still in the frame: only its pulse and the ripples
        // down its arms and tentacles. Portrait: centred, bell in the upper third.
        let portrait = dims.h > dims.w;
        let j = &mut jellies[0];
        j.xf = if portrait { 0.0 } else { 0.36 };
        j.z = 0.0;
        j.r = if portrait { 3.1 } else { 4.6 };
        j.fixed_y = Some(if portrait { 4.2 } else { 4.6 });
        j.tilt = 0.08;
        j.tentacles = 13;
        // ?hue picks its colour; otherwise it's random each time it starts
        // (`still_hue`: the picture tests' moment's pick, any whole number, taken
        // modulo the palette's size as jellyfish.js does: grey has 5 hues, not 6)
        let still_hue = opts.get("still_hue").and_then(|v| v.parse::<usize>().ok());
        j.hue = match (opts.get("hue").and_then(|v| v.parse::<f64>().ok()), still_hue) {
            (Some(h), _) => h.clamp(1.0, 6.0).round() as usize - 1,
            (None, Some(h)) => h % tint.hues.len(),
            (None, None) => (roll(&mut dice) * 6.0) as usize,
        };
    }
    // Marine snow: x as a fraction of the visible width, so it fills wide screens too
    let mut snow: Vec<f32> = Vec::new();
    for _ in 0..600 {
        let (x, y, z, m) = (random.next() * 2.0 - 1.0, random.next() * 20.0 - 10.0, random.next() * 16.0 - 8.0, random.next());
        snow.extend([x as f32, y as f32, z as f32, m as f32, 3.0]);
    }
    if opts.get("specks").is_some_and(|v| v == "0") {
        snow.clear(); // plain black water
    }
    // Extras, made up front and faded in and out. They use their own random
    // numbers, so the usual jellies keep their exact places.
    if !hero {
        let mut random = Seeded::new(777);
        for k in 0..MAX_JELLIES.saturating_sub(count) {
            let mut j = blank(true);
            // golden-ratio steps across the width, so each new extra lands far from the ones before it
            j.xf = ((k as f64 * 0.618 + 0.11) % 1.0) * 1.9 - 0.95 + (random.next() - 0.5) * 0.1;
            j.z = (random.next() * 2.0 - 1.0) * 3.0;
            j.yf = random.next();
            j.r = 1.1 + random.next() * 1.2;
            j.period = 2.6 + random.next() * 1.6;
            j.phase = random.next() * 10.0;
            j.speed = 0.18 + random.next() * 0.14;
            j.tilt = (random.next() - 0.5) * 0.5;
            j.hue = (count + k) % tint.hues.len();
            j.tentacles = 8 + (random.next() * 6.0).floor() as usize;
            j.seed = (count + k) as i32 * 97;
            jellies.push(j);
        }
    }
    for j in &mut jellies {
        j.samples = template(j, size);
    }
    let font = FontSize { rows: 105.0, min: 6.0, max: 12.0, line: 1.02 }.free_in_still(opts);
    let glyphs = ".'`:|!:;.:-=+*oO#%@░▒▓";
    let draws = match gpu {
        Some(gpu) => Draws::Gpu(Box::new(gpu_side(gpu, to, dims, glyphs, &jellies, &snow))),
        None => Draws::Cpu(Grid::lit_cpu(to, "jellyfish", font, glyphs, Flags::default()), cpu::Light::new((dims.cols * dims.rows) as usize)),
    };
    Box::new(Jellyfish {
        hero,
        dims,
        draws,
        snow,
        tint,
        size,
        scramble: opts.get("scramble").is_none_or(|v| v != "0"),
        jellies,
        count,
        clock: 0.0,
        lantern_check: 0.0,
        pulse_clock: 0,
        fresh: Fresh::default(),
        last: None,
        last_flash: 0.0,
        dice,
    })
}

/// The graphics card's side: the samples' vertex buffers, the pipeline that adds their light up, the glow and characters
fn gpu_side(gpu: &Gpu, to: Target, dims: Dims, glyphs: &str, jellies: &[Jelly], snow: &[f32]) -> GpuJelly {
    let cells = |label| {
        gpu.device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: dims.cols, height: dims.rows, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: HALF,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default())
    };
    let (light, tent) = (cells("jelly light"), cells("jelly tentacles"));
    let module = shader(gpu, "jelly points", &[include_str!("../jelly.wgsl")]);
    let numbers = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("jelly numbers"), size: (SLOT * (1 + MAX_JELLIES)) as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    // one block of numbers, read at a different place for each jelly (a "dynamic offset")
    let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("jelly"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: wgpu::BufferSize::new(208) },
            count: None,
        }],
    });
    let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("jelly"),
        layout: &layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &numbers, offset: 0, size: wgpu::BufferSize::new(208) }) }],
    });
    let pipeline_layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("jelly"), bind_group_layouts: &[Some(&layout)], ..Default::default() });
    // light adds up: each point's colour is added to what is there
    let add = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
    let adding = Some(wgpu::ColorTargetState { format: HALF, blend: Some(wgpu::BlendState { color: add, alpha: add }), write_mask: wgpu::ColorWrites::ALL });
    let points_pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("jelly points"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_point"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout { array_stride: 20, step_mode: wgpu::VertexStepMode::Vertex, attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32] })],
        },
        fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs_point"), compilation_options: Default::default(), targets: &[adding.clone(), adding] }),
        primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::PointList, ..Default::default() },
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    // the glow and the characters: textures 0 tmp, 1 glow (made here), 2 light, 3 tentacles
    let parts = [include_str!("../common.wgsl"), include_str!("../jellyglyph.wgsl")];
    let passes = [
        PassSpec { entry: "fs_blur_x", uniform: false, out: &[0], ins: &[(1, 2)], atlas: None, sampler: None },
        PassSpec { entry: "fs_blur_y", uniform: false, out: &[1], ins: &[(5, 0)], atlas: None, sampler: None },
        PassSpec { entry: "fs_glyph", uniform: true, out: &[], ins: &[(1, 2), (2, 3), (3, 1)], atlas: Some(4), sampler: None },
    ];
    let half = TexSpec { size: None, format: HALF };
    let layers = Layers::new(gpu, to.format, dims, "jellyfish", &parts, glyphs, &[half, half], vec![light.clone(), tent.clone()], &passes, 2);
    GpuJelly { layers, points: points_pipeline, bind, numbers, light, tent, snow: points(gpu, snow), verts: jellies.iter().map(|j| points(gpu, &j.samples)).collect() }
}

/// A random number 0..1 (xorshift): where lanterns and pulses land need not repeat
fn roll(state: &mut u64) -> f64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state >> 11) as f64 / (1u64 << 53) as f64
}

impl Jellyfish {
    fn visible(&self, i: usize) -> bool {
        let (j, d) = (&self.jellies[i], &self.dims);
        j.presence > 0.5 && j.screen.is_some_and(|s| s.0 > 0.0 && s.0 < d.w as f64 && s.1 > d.h as f64 * 0.1 && s.1 < d.h as f64 * 0.9)
    }
    fn leaving(&self, i: usize) -> bool {
        let (j, d) = (&self.jellies[i], &self.dims);
        j.presence <= 0.5 || j.screen.is_none_or(|s| s.0 < 0.0 || s.0 > d.w as f64 || s.1 < d.h as f64 * 0.04 || s.1 > d.h as f64)
    }

    /// A jelly for a new lantern: one low on the screen (jellies rise, so it stays longest)
    fn lantern_jelly(&mut self, skip: Option<usize>) -> usize {
        let h = self.dims.h as f64;
        let free: Vec<usize> = (0..self.jellies.len()).filter(|&i| Some(i) != skip && self.visible(i) && self.jellies[i].lanterns.is_empty()).collect();
        let low: Vec<usize> = free.iter().copied().filter(|&i| self.jellies[i].screen.unwrap().1 > h * 0.45).collect();
        let pool = if low.is_empty() { free } else { low };
        if !pool.is_empty() {
            return pool[(roll(&mut self.dice) * pool.len() as f64) as usize];
        }
        // none free: share the visible jelly with the fewest
        let mut shared: Vec<usize> = (0..self.jellies.len()).filter(|&i| Some(i) != skip && self.visible(i)).collect();
        shared.sort_by_key(|&i| self.jellies[i].lanterns.len());
        shared.first().copied().or_else(|| (0..self.jellies.len()).find(|&i| Some(i) != skip && self.jellies[i].presence > 0.5)).unwrap_or(0)
    }
    fn lantern_of(&self, source: &str) -> Option<usize> {
        self.jellies.iter().position(|j| j.lanterns.iter().any(|l| l.source == source))
    }
    fn give(&mut self, i: usize, source: &str, rgb: Rgb) {
        let j = &mut self.jellies[i];
        j.lanterns.retain(|l| l.source != source);
        j.lanterns.push(Lantern { source: source.to_string(), rgb });
    }
    fn take(&mut self, source: &str) {
        for j in &mut self.jellies {
            j.lanterns.retain(|l| l.source != source);
        }
    }

    /// The lantern a jelly shows now (several: one after another)
    fn shown(&self, j: &Jelly) -> Option<Rgb> {
        if j.lanterns.is_empty() { None } else { Some(j.lanterns[(self.clock / 4.0).floor() as usize % j.lanterns.len()].rgb) }
    }
    /// How lit a jelly is: a pulse, or its lantern (breathing slowly)
    fn lit(&self, j: &Jelly) -> f64 {
        let lantern = j.lantern_amt * (0.86 + 0.14 * (self.clock * 1.3 + j.phase).sin()) * (1.0 - 0.85 * j.drain);
        j.glow_amt.max(lantern)
    }
    /// A jelly's colours, tinted towards a pulse's or its lantern's colour
    fn colours(&mut self, i: usize) -> Hue {
        let base = self.tint.hues[self.jellies[i].hue % self.tint.hues.len()];
        let a = self.lit(&self.jellies[i]);
        if a < 0.01 {
            return base;
        }
        let rgb = if self.jellies[i].glow_amt >= a - 1e-6 {
            self.jellies[i].glow_rgb
        } else {
            // a lantern fading out keeps the colour it had
            let now = self.shown(&self.jellies[i]).or(self.jellies[i].last_lantern);
            self.jellies[i].last_lantern = now;
            now
        };
        let Some(rgb) = rgb else { return base };
        let mix = |c: Rgb, k: f64| [c[0] + (rgb[0] - c[0]) * k, c[1] + (rgb[1] - c[1]) * k, c[2] + (rgb[2] - c[2]) * k];
        Hue { bell: mix(base.bell, a * 0.85), glow: mix(base.glow, a.min(1.0)), tent: mix(base.tent, a * 0.7) }
    }

    /// One jelly at time t: where it is, how contracted, how bright. None when it's faded out.
    fn state(&mut self, i: usize, t: f64) -> Option<State> {
        let (w, h) = (self.dims.w as f64, self.dims.h as f64);
        let (focal, half_w, size) = (h / 20.0 * CAM_DIST, 10.0 * w / h, self.size);
        let j = &self.jellies[i];
        let p = pulse(t, j.period, j.phase).max(0.75 * j.excite);
        let push = push_of(j, t);
        // It rises steadily, with a push on each contraction, wrapping over a band
        // taller than the screen, and fades over the last couple of units at each end
        let travel = j.speed * t + PUSH * push;
        let bottom = -10.5 - j.r * size;
        let top = 10.5 + j.r * size + 2.5;
        let span = top - bottom;
        let y = j.fixed_y.unwrap_or(bottom + (travel + j.yf * span).rem_euclid(span));
        let fade = if j.fixed_y.is_some() { 1.0 } else { ((y - bottom) / 2.5).min((top - y) / 2.5).clamp(0.0, 1.0) } * j.presence;
        if fade <= 0.0 {
            self.jellies[i].screen = None; // not on screen: no hover, no pulses
            return None;
        }
        let sway = if j.fixed_y.is_some() { 0.0 } else { 1.0 };
        let cx = j.xf * half_w * 0.9 + (t * 0.07 + j.seed as f64).sin() * 0.8 * sway;
        let cz = j.z + (t * 0.05 + j.seed as f64).cos() * 0.6 * sway;
        let r = j.r * size * (1.0 - 0.18 * p); // narrower when contracted
        let hb = j.r * size * (0.5 + 0.25 * p); // a shallow umbrella, taller when contracted
        let flash = (0.8 + 0.55 * p) * (1.0 + 1.4 * j.excite) * (1.0 + 0.8 * self.lit(j));
        let jr = j.r * size;
        // where the bell is on screen, for the hover check
        let (cp, sp) = (PITCH.cos(), PITCH.sin());
        let (py, pz) = (y + hb * 0.4, cz);
        let (y2, z2) = (py * cp - pz * sp, py * sp + pz * cp + CAM_DIST);
        let screen = (w / 2.0 + cx * focal / z2, h / 2.0 - y2 * focal / z2, r * focal / z2);
        self.jellies[i].screen = Some(screen);
        let col = self.colours(i);
        Some(State { p, push, y, fade, cx, cz, r, hb, flash, jr, col })
    }

    /// Reactions, once a frame: messages, the waiting apps' lanterns, the count, the flash
    fn react(&mut self, look: &Look, dt: f64) {
        let apps = look.apps;
        // lanterns follow the list of waiting apps
        let gone: Vec<String> = self.jellies.iter().flat_map(|j| j.lanterns.iter()).filter(|l| !apps.waiting.iter().any(|w| w.source == l.source)).map(|l| l.source.clone()).collect();
        for source in gone {
            self.take(&source);
        }
        for w in &apps.waiting {
            let rgb = [w.colour[0] as f64 * 255.0, w.colour[1] as f64 * 255.0, w.colour[2] as f64 * 255.0];
            // it keeps its jelly (the colour may have changed)
            let i = match self.lantern_of(&w.source) {
                Some(i) => i,
                None => self.lantern_jelly(None),
            };
            self.give(i, &w.source, rgb);
        }
        // a message: the app's lantern jelly if it has one, so the arrival and what's
        // left waiting are the same jelly; else one on screen that pulsed longest ago
        let (w, h) = (self.dims.w as f64, self.dims.h as f64);
        for m in self.fresh.messages(apps) {
            let mut pick = self.lantern_of(&m.source).filter(|&i| self.visible(i));
            if pick.is_none() {
                let present: Vec<usize> = (0..self.jellies.len()).filter(|&i| self.jellies[i].presence > 0.5).collect();
                let on_screen: Vec<usize> = present.iter().copied().filter(|&i| self.jellies[i].screen.is_some_and(|s| s.0 > 0.0 && s.0 < w && s.1 > 0.0 && s.1 < h)).collect();
                let pool = if on_screen.is_empty() { present } else { on_screen };
                // ties: any of them, so pulses land all over
                let mut order: Vec<(i64, f64, usize)> = pool.iter().map(|&i| (self.jellies[i].pulsed_at, roll(&mut self.dice), i)).collect();
                order.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
                pick = order.first().map(|o| o.2);
            }
            let Some(i) = pick else { continue };
            self.pulse_clock += 1;
            let j = &mut self.jellies[i];
            j.glow_rgb = Some([m.colour[0] as f64 * 255.0, m.colour[1] as f64 * 255.0, m.colour[2] as f64 * 255.0]);
            j.glow_amt = 1.0;
            j.glow_tau = (m.tau / 3.0).max(0.2); // mostly gone after the afterglow
            j.excite = j.excite.max(0.8); // contracts as it lights up
            j.pulsed_at = self.pulse_clock;
        }
        // a flash: every jelly contracts and brightens
        let age = apps.flash_age(look.now);
        if age < self.last_flash {
            for j in &mut self.jellies {
                j.excite = 1.0;
            }
        }
        self.last_flash = age;
        // extra jellies: one per 3 waiting
        let extras = self.jellies.len() - self.count;
        let wanted = extras.min((apps.count as f64 / 3.0).ceil() as usize);

        self.clock += dt;
        self.lantern_check += dt;
        if self.lantern_check > 1.0 {
            // a lantern on a jelly leaving at the top moves to another
            self.lantern_check = 0.0;
            for i in 0..self.jellies.len() {
                if self.jellies[i].lanterns.is_empty() || !self.leaving(i) {
                    continue;
                }
                let moving: Vec<(String, Rgb)> = self.jellies[i].lanterns.iter().map(|l| (l.source.clone(), l.rgb)).collect();
                for (source, rgb) in moving {
                    let next = self.lantern_jelly(Some(i));
                    if next == i || !self.visible(next) {
                        continue;
                    }
                    self.take(&source);
                    self.give(next, &source, rgb);
                }
            }
        }
        let count = self.count;
        for (i, j) in self.jellies.iter_mut().enumerate() {
            j.glow_amt *= (-dt / j.glow_tau).exp();
            // lanterns fade in and out over about 1.5 s, extras over 3 s
            let want = if j.lanterns.is_empty() { 0.0 } else { 1.0 };
            j.lantern_amt += (want - j.lantern_amt).clamp(-dt / 1.5, dt / 1.5);
            if j.extra {
                let want = if i - count < wanted { 1.0 } else { 0.0 };
                j.presence += (want - j.presence).clamp(-dt / 3.0, dt / 3.0);
            }
        }
    }

    /// Hover: the jelly under the cursor dissolves into shading blocks; a lantern
    /// under it drains its colour. Returns the scramble (x, y, radius, amount) and
    /// the waiting app the cursor is on.
    fn hover(&mut self, look: &Look, dt: f64) -> ([f32; 4], Option<String>) {
        let mut scramble = [0.0, 0.0, 1.0, 0.0];
        let top = self.jellies.iter().filter(|j| j.stir > 0.01 && j.screen.is_some()).max_by(|a, b| a.stir.total_cmp(&b.stir));
        if let (Some(top), Some((x, y))) = (top, look.cursor) {
            let amount = if self.scramble { top.stir * 0.4 } else { 0.0 };
            scramble = [x, y, top.screen.unwrap().2.max(20.0) as f32, amount as f32];
        }
        let mut over_app = None;
        let clock = self.clock;
        for j in &mut self.jellies {
            j.excite *= (-dt / 1.5).exp();
            let over = match (look.cursor, j.screen) {
                (Some((x, y)), Some(s)) => ((x as f64 - s.0) / (s.2 * 1.3)).hypot((y as f64 - s.1) / (s.2 * 1.1)) < 1.0,
                _ => false,
            };
            j.stir = if over { (j.stir + dt * 2.5).min(1.0) } else { j.stir * (-dt / 1.2).exp() };
            // real time, not frames; its colour drains over the 0.8 s it takes to be seen
            j.over_since = if over { j.over_since.or(Some(look.now)) } else { None };
            j.drain = match j.over_since {
                Some(since) if !j.lanterns.is_empty() => ((look.now - since) / 0.8).min(1.0),
                _ => 0.0,
            };
            if over && !j.lanterns.is_empty() && over_app.is_none() {
                over_app = Some(j.lanterns[(clock / 4.0).floor() as usize % j.lanterns.len()].source.clone());
            }
        }
        (scramble, over_app)
    }
}

impl Painter for Jellyfish {
    fn hue(&self) -> Option<usize> {
        self.hero.then(|| self.jellies[0].hue)
    }

    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        self.frame(&mut Out::Gpu(gpu, target), look)
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        self.frame(&mut Out::Cpu(frame), look)
    }
}

impl Jellyfish {
    /// Work out a frame and draw it wherever it goes
    fn frame(&mut self, out: &mut Out, look: &Look) -> Option<String> {
        let t = look.t;
        let dt = self.last.map_or(0.0, |l| (look.now - l).clamp(0.0, 0.2));
        self.last = Some(look.now);
        self.react(look, dt);
        let (scramble, over) = self.hover(look, dt);

        // ---- the numbers: what is the same for all, then one block per jelly ----
        let d = self.dims;
        let (w, h) = (d.w as f64, d.h as f64);
        // Far away with a narrow view, so tentacles hang straight; about 20 units of water from top to bottom
        let focal = h / 20.0 * CAM_DIST;
        let tint = self.tint;
        let shared: [f32; 24] = [
            1.0, 0.0, PITCH.cos() as f32, PITCH.sin() as f32, // the camera: no yaw, a little pitch
            d.w, d.h, CAM_DIST as f32, focal as f32,
            d.cw, d.ch, d.cols as f32, d.rows as f32,
            tint.deep[0] as f32, tint.deep[1] as f32, tint.deep[2] as f32, t as f32,
            tint.snow[0] as f32, tint.snow[1] as f32, tint.snow[2] as f32, (10.0 * w / h) as f32,
            bell_step() as f32, bell_ring() as f32, LINE_STEP as f32, 0.0,
        ];
        let mut block = vec![0f32; SLOT / 4 * (1 + MAX_JELLIES)];
        block[..24].copy_from_slice(&shared);
        let mut draws: Vec<(usize, usize)> = Vec::new(); // which jelly, which block
        for i in 0..self.jellies.len().min(MAX_JELLIES) {
            let Some(s) = self.state(i, t) else { continue };
            let j = &self.jellies[i];
            let slot = draws.len() + 1;
            let at = slot * SLOT / 4;
            block[at..at + 24].copy_from_slice(&shared);
            block[at + 23] = j.tentacles as f32;
            let own: [f32; 28] = [
                s.cx as f32, s.y as f32, s.cz as f32, s.fade as f32,
                j.tilt.cos() as f32, j.tilt.sin() as f32, s.r as f32, s.hb as f32,
                s.p as f32, s.flash as f32, j.excite as f32, s.jr as f32,
                j.period as f32, j.phase as f32, s.push as f32, 0.0,
                s.col.bell[0] as f32, s.col.bell[1] as f32, s.col.bell[2] as f32, 0.0,
                s.col.glow[0] as f32, s.col.glow[1] as f32, s.col.glow[2] as f32, 0.0,
                s.col.tent[0] as f32, s.col.tent[1] as f32, s.col.tent[2] as f32, 0.0,
            ];
            block[at + 24..at + 52].copy_from_slice(&own);
            draws.push((i, slot));
        }
        let bucket = ((look.now * 1000.0 / 90.0).floor() % 10000.0) as f32;
        match (&mut self.draws, out) {
            (Draws::Gpu(g), Out::Gpu(gpu, target)) => g.draw(gpu, target, t, &block, &draws, scramble, bucket),
            (Draws::Cpu(grid, light), out) => {
                // the light: every sample adds to its cell, the snow first, then each jelly (the order the graphics card draws them)
                light.clear();
                light.add(&cpu::J::new(&block[..52]), &self.snow);
                for &(i, slot) in &draws {
                    light.add(&cpu::J::new(&block[slot * SLOT / 4..slot * SLOT / 4 + 52]), &self.jellies[i].samples);
                }
                cpu::characters(grid, light, scramble, bucket);
                grid.draw_to(out, t as f32);
            }
            _ => {}
        }
        over
    }
}

impl GpuJelly {
    /// The light on the graphics card: every sample a point, adding up; then the glow and the characters
    #[allow(clippy::too_many_arguments)]
    fn draw(&mut self, gpu: &Gpu, target: &wgpu::TextureView, t: f64, block: &[f32], draws: &[(usize, usize)], scramble: [f32; 4], bucket: f32) {
        gpu.queue.write_buffer(&self.numbers, 0, bytemuck::cast_slice(block));
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        {
            let attach = |view| Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("jelly light"),
                color_attachments: &[attach(&self.light), attach(&self.tent)],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.points);
            if let Some((buffer, count)) = &self.snow {
                pass.set_bind_group(0, &self.bind, &[0]);
                pass.set_vertex_buffer(0, buffer.slice(..));
                pass.draw(0..*count, 0..1);
            }
            for &(i, slot) in draws {
                if let Some((buffer, count)) = &self.verts[i] {
                    pass.set_bind_group(0, &self.bind, &[(slot * SLOT) as u32]);
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..*count, 0..1);
                }
            }
        }
        gpu.queue.submit([encoder.finish()]);
        self.layers.draw(gpu, target, t as f32, 0.0, 0.0, &[scramble, [bucket, 0.0, 0.0, 0.0]]);
    }
}
