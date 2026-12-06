//! Black hole, drawn as orbit trails (src/wallpapers/blackholetrails.js,
//! ?view=trails | sweep): the disk as a long exposure. Rings of gas orbit the
//! hole, each carrying a streak or two of light, brightest at its head and
//! fading behind, drifting slowly inward; the inner orbits turn faster.
//!
//! The light is bent by the hole for real: a table, worked out once at start,
//! of where a ray from the eye with impact parameter b crosses each radius
//! (Schwarzschild, u'' = 3u² − u), turned round into "a point at radius r seen
//! at angle phi round the hole shows up at b".
//!
//! Drawing: real thin lines, not characters. Every orbit is one instance of a
//! fixed ring of line segments; the vertex shader (trails.wgsl) places them
//! through the table and fades each streak, so a frame sends only a few
//! numbers. A blurred quarter-size copy is added on top as the glow. The
//! lines are one CSS pixel wide on every screen: the picture is drawn at CSS
//! size and stretched (on a 2x screen device-pixel lines read as dashes).
//!
//! Reactions, drawn over the picture: a message lights a long trail in the
//! app's colour and the hole's edge flares in it; every waiting app is a
//! bright clump on a slow orbit until the cursor rests on it (then it fades
//! where it is); a flash brightens every trail.

mod cpu;

use super::blackhole::palette;
use super::techy::{Rgb, mixc};
use super::{Device, Look, Opts, Out, Painter, Target};
use crate::cpu::Frame;
use crate::gpu::{Gpu, shader};
use crate::noise::{hash, sstep};
use std::f64::consts::{PI, TAU};
use wgpu::util::DeviceExt;

struct View {
    /// elevation above the disk, degrees
    elev: f64,
    /// the shadow's radius as a share of the screen
    size: f64,
    /// the disk's outer edge (M)
    rout: f64,
    /// how far down the hole sits
    cy: f64,
    roll: f64,
    count: i32,
    spread: f64,
    gain: f64,
    crop: bool,
    /// on the CPU (DEC-2): draw every this many orbits, each this much brighter to
    /// keep the light (measured: a little over n, as the picture overlaps fewer
    /// lines where they cross)
    cpu_every: usize,
    cpu_light: f32,
}
const TRAILS: View = View { elev: 9.0, size: 0.12, rout: 36.0, cy: 0.5, roll: 0.0, count: 1700, spread: 1.25, gain: 1.9, crop: false, cpu_every: 1, cpu_light: 1.0 };
const SWEEP: View = View { elev: 14.0, size: 0.095, rout: 95.0, cy: 0.44, roll: -0.16, count: 2600, spread: 1.45, gain: 1.6, crop: true, cpu_every: 2, cpu_light: 2.13 };

const R_IN: f64 = 6.0;
const SPEED: f64 = 0.35; // rad/s at the inner edge
const COLOUR_BINS: usize = 24;
const ODD: [Rgb; 3] = [[1.0, 0.8, 0.45], [1.0, 0.45, 0.35], [0.95, 0.95, 0.6]]; // a few streaks another colour
const SEGS: u32 = 320; // line segments per orbit
const GLOW: f32 = 0.5;
/// the glow's source is drawn a quarter the size, so its lines are four pixels wide
const GLOW_SOURCE: f32 = 0.25;
/// On the CPU the glow is left out (DEC-2: it costs a third of the frame) and the
/// lines are this much brighter instead, so the picture keeps its light (measured)
const CPU_NO_GLOW: f64 = 1.31;
/// a waiting app's place on the disk, by its number
const SLOTS: [f64; 6] = [0.12, 0.3, 0.2, 0.42, 0.26, 0.36];

// ---- the lens table ----
const NR: usize = 160;
const NPHI: usize = 400;
const R_MIN: f64 = 4.5;
const R_MAX: f64 = 110.0;

struct Lens {
    tab: Vec<f32>,
    dphi: f64,
    ks: f64,
}
impl Lens {
    /// b for every radius (rows) and angle round the hole (columns); -1 where no ray gets there
    fn new() -> Lens {
        let shadow = 3.0 * 3f64.sqrt();
        let (dphi, ks) = (TAU / (NPHI - 1) as f64, (NR - 1) as f64 / (R_MAX / R_MIN).ln());
        let mut bs = Vec::new();
        for i in 0..40 {
            bs.push(0.001 + (shadow - 3.2) * i as f64 / 39.0);
        }
        for i in 0..120 {
            bs.push(shadow - 10f64.powf(-4.0 + 3.5 * (1.0 - i as f64 / 119.0))); // spiralling in
        }
        for i in 0..220 {
            bs.push(shadow + 10f64.powf(-4.0 + 4.5 * (i as f64 / 219.0))); // round the hole and out
        }
        for i in 1..=300 {
            bs.push(shadow + 3.17 + (130.0 - shadow - 3.17) * (i as f64 / 300.0).powf(1.3));
        }
        // every ray's radius at each angle of the table (NaN: fell in, infinity: gone)
        const SUB: usize = 4;
        let h = dphi / SUB as f64;
        let f = |u: f64| 3.0 * u * u - u;
        let mut rb = vec![0f64; bs.len() * NPHI];
        for (i, &b) in bs.iter().enumerate() {
            let (mut u, mut v, mut state) = (0.0, 1.0 / b, 0);
            rb[i * NPHI] = f64::INFINITY;
            for j in 1..NPHI {
                for _ in 0..SUB {
                    if state != 0 {
                        break;
                    }
                    // one Runge-Kutta step of u'' = 3u² − u
                    let (k1u, k1v) = (v, f(u));
                    let (k2u, k2v) = (v + h / 2.0 * k1v, f(u + h / 2.0 * k1u));
                    let (k3u, k3v) = (v + h / 2.0 * k2v, f(u + h / 2.0 * k2u));
                    let (k4u, k4v) = (v + h * k3v, f(u + h * k3u));
                    u += h / 6.0 * (k1u + 2.0 * k2u + 2.0 * k3u + k4u);
                    v += h / 6.0 * (k1v + 2.0 * k2v + 2.0 * k3v + k4v);
                    if u > 0.5 {
                        state = 1;
                    } else if u < 0.0 {
                        state = 2;
                    }
                }
                rb[i * NPHI + j] = match state {
                    0 => 1.0 / u,
                    1 => f64::NAN,
                    _ => f64::INFINITY,
                };
            }
        }
        // turned round: for each angle, the smallest b whose ray crosses each radius there
        let mut tab = vec![-1f32; NR * NPHI];
        for k in 0..NR {
            tab[k * NPHI] = 0.0;
        }
        let r_at = |k: usize| R_MIN * (k as f64 / ks).exp();
        for j in 1..NPHI {
            for i in 0..bs.len() - 1 {
                let (r0, r1) = (rb[i * NPHI + j], rb[(i + 1) * NPHI + j]);
                if !r0.is_finite() || !r1.is_finite() || r1 <= r0 {
                    continue;
                }
                let ka = ((r0 / R_MIN).ln() * ks).ceil().max(0.0) as usize;
                let kb = ((r1 / R_MIN).ln() * ks).floor().min((NR - 1) as f64);
                if kb < 0.0 {
                    continue;
                }
                for k in ka..=kb as usize {
                    if tab[k * NPHI + j] < 0.0 {
                        tab[k * NPHI + j] = (bs[i] + (bs[i + 1] - bs[i]) * (r_at(k) - r0) / (r1 - r0)) as f32;
                    }
                }
            }
        }
        Lens { tab, dphi, ks }
    }
    /// kept in step with lens() in trails.wgsl
    fn at(&self, r: f64, phi: f64) -> f64 {
        let fk = ((r / R_MIN).ln() * self.ks).clamp(0.0, NR as f64 - 1.001);
        let fj = (phi / self.dphi).clamp(0.0, NPHI as f64 - 1.001);
        let (k, j) = (fk.floor() as usize, fj.floor() as usize);
        let (u, w, i) = (fj - j as f64, fk - k as f64, k * NPHI + j);
        let (a, b, c, d) = (self.tab[i] as f64, self.tab[i + 1] as f64, self.tab[i + NPHI] as f64, self.tab[i + NPHI + 1] as f64);
        if a < 0.0 || b < 0.0 || c < 0.0 || d < 0.0 {
            return -1.0;
        }
        (a + (b - a) * u) * (1.0 - w) + (c + (d - c) * u) * w
    }
}

/// Where the disk is on the screen (CSS px)
struct Place {
    w: f64,
    h: f64,
    scale: f64,
    cx: f64,
    cy: f64,
    shadow_px: f64,
    se: f64,
    ce: f64,
    roll_c: f64,
    roll_s: f64,
}
impl Place {
    /// A point of the disk (radius r, angle a) on the screen through the lens
    /// table, and whether it is behind the hole. None: nowhere
    fn project(&self, lens: &Lens, r: f64, a: f64) -> Option<(f64, f64, bool)> {
        let (ca, sa) = (a.cos(), a.sin()); // +sin: away from us
        let (dx, dy, depth) = (ca, sa * self.se, sa * self.ce);
        let b = lens.at(r, (-depth).clamp(-1.0, 1.0).acos());
        if b < 0.0 {
            return None;
        }
        let l = dx.hypot(dy).max(1e-6);
        let (ix, iy) = (dx * b / l, dy * b / l);
        Some((self.cx + (ix * self.roll_c - iy * self.roll_s) * self.scale, self.cy - (ix * self.roll_s + iy * self.roll_c) * self.scale, depth > 0.0))
    }
    /// Behind the hole and inside its shadow
    fn hidden(&self, p: (f64, f64, bool)) -> bool {
        p.2 && (p.0 - self.cx).hypot(p.1 - self.cy) < self.shadow_px
    }
}

/// A seen app's clump, fading where it is
struct Gone {
    colour: [f32; 3],
    r: f64,
    a: f64,
    t0: f64,
    i: usize,
}

/// A vertex of what is drawn over the picture (trails.wgsl vs_over)
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct OverVertex {
    p: [f32; 2],
    local: [f32; 4],
    col: [f32; 4],
    kind: f32,
}

struct Trails {
    view: &'static View,
    lens: Lens,
    place: Place,
    dpr: f32,
    /// the inner edge's far side, bent over the hole (where the ring flares)
    far: Vec<(f64, f64)>,
    ring_col: Rgb,
    glow: bool,
    /// on the CPU, animating: no glow (brighter lines instead) and, on sweep, fewer orbits (DEC-2)
    lighter: bool,
    draws: Draws,
    // reactions
    angles: [Option<f64>; 8],
    gone: Vec<Gone>,
    known: Vec<u64>,
    last: Option<f64>,
}

/// How the trails are drawn: on the graphics card, or on the CPU (cpu.rs)
enum Draws {
    Gpu(Box<GpuTrails>),
    Cpu(Box<cpu::Pictures>),
}

/// The graphics card's side: the orbits, stars and dark in buffers, the passes' pipelines and pictures
struct GpuTrails {
    orbits: u32,
    stars: u32,
    dark: u32,
    numbers: wgpu::Buffer,
    scene_bind: wgpu::BindGroup,
    orbit_buf: wgpu::Buffer,
    star_buf: wgpu::Buffer,
    dark_buf: wgpu::Buffer,
    over_buf: wgpu::Buffer,
    /// streaks into the glow's source, and into the picture
    streaks: [wgpu::RenderPipeline; 2],
    star_pipe: wgpu::RenderPipeline,
    dark_pipe: wgpu::RenderPipeline,
    blur_pipe: wgpu::RenderPipeline,
    add_pipe: wgpu::RenderPipeline,
    copy_pipe: wgpu::RenderPipeline,
    over_pipe: wgpu::RenderPipeline,
    /// the picture with four samples a pixel (smooth lines), and what they come down to
    many: wgpu::TextureView,
    pic: wgpu::TextureView,
    glows: [wgpu::TextureView; 2],
    pic_bind: wgpu::BindGroup,
    glow_binds: [wgpu::BindGroup; 2],
}

const SLOT: u64 = 256; // one draw's numbers (16 floats, at the spacing the GPU asks for)
const MOST_OVER: usize = 6000; // vertices over the picture

pub fn trails(gpu: &Gpu, to: Target, opts: &Opts) -> Box<dyn Painter> {
    make(Some(gpu), to, opts)
}
pub fn trails_cpu(to: Target, opts: &Opts) -> Option<Box<dyn Painter>> {
    Some(make(None, to, opts))
}

fn make(gpu: Device, to: Target, opts: &Opts) -> Box<dyn Painter> {
    let view: &'static View = if opts.get("view").is_some_and(|v| v == "sweep") { &SWEEP } else { &TRAILS };
    let tint = match opts.get("tint").map(String::as_str) {
        Some(t @ ("fire" | "natural" | "cool" | "green")) => t,
        _ => "spectrum",
    };
    let (heat_stops, star) = palette(tint);
    let heat = |h: f64| {
        let f = h.clamp(0.0, 1.0) * 4.0;
        let i = (f.floor() as usize).min(3);
        mixc(heat_stops[i], heat_stops[i + 1], f - i as f64)
    };
    let lens = Lens::new();

    // ---- the screen ----
    let (w, h) = ((to.px_w as f32 / to.dpr) as f64, (to.px_h as f32 / to.dpr) as f64);
    let shadow = 3.0 * 3f64.sqrt();
    let unit = if view.crop { h.min(w / 1.4) } else { h.min(w / 1.6) };
    let mut shadow_px = unit * view.size;
    let mut scale = shadow_px / shadow;
    // the whole disk fits across the screen (sweep is cropped on purpose)
    if !view.crop {
        scale = scale.min(0.47 * w / (1.08 * view.rout));
        shadow_px = scale * shadow;
    }
    let e = view.elev.to_radians();
    let place = Place { w, h, scale, cx: w * 0.5, cy: h * view.cy, shadow_px, se: e.sin(), ce: e.cos(), roll_c: view.roll.cos(), roll_s: view.roll.sin() };

    // ---- the orbits (fixed: seeded), innermost first ----
    // per orbit: r, omega, brightness, 0 | colour | streak 1 | streak 2 (start angle, length, brightness)
    let mut orbits: Vec<[f32; 13]> = (0..view.count)
        .map(|k| {
            let x = hash(k, 1, 0).powf(view.spread); // more of them further in
            let r = R_IN + x * (view.rout - R_IN);
            // colour: white-hot inside to red outside, but mixed streak by streak
            let hue = (1.05 - 1.15 * x.powf(0.8) + (hash(k, 6, 0) - 0.5) * 0.7).clamp(0.0, 1.0);
            let col = if hash(k, 3, 0) > 0.94 {
                ODD[(hash(k, 4, 0) * 3.0) as usize]
            } else {
                let bin = ((hue * COLOUR_BINS as f64) as usize).min(COLOUR_BINS - 1);
                heat((bin as f64 + 0.5) / COLOUR_BINS as f64)
            };
            let streak = |j: i32| [hash(k, 10 + j, 0) * TAU, 0.25 + 1.9 * hash(k, 20 + j, 0).powf(1.6), 0.12 + 0.88 * hash(k, 30 + j, 0).powi(3)];
            let (t1, t2) = (streak(0), if hash(k, 2, 0) > 0.6 { streak(1) } else { [0.0, 1.0, 0.0] });
            let env = sstep(0.0, 0.04, x) * (0.3 + 0.7 * (1.0 - x).powf(0.7)) * (0.6 + 0.4 * hash(k, 7, 0));
            // a wide line on the web is a brighter one here (the lines are all one pixel wide)
            let light = env * if hash(k, 5, 0) > 0.6 { 1.0 } else { 0.6 };
            let omega = SPEED * (R_IN / r).powf(1.5);
            [r, omega, light, 0.0, col[0], col[1], col[2], t1[0], t1[1], t1[2], t2[0], t2[1], t2[2]].map(|v| v as f32)
        })
        .collect();
    orbits.sort_by(|a, b| a[0].total_cmp(&b[0]));

    // ---- the stars ----
    let n = (w * h / 2600.0).round() as i32;
    let stars: Vec<[f32; 6]> = (0..n)
        .map(|i| {
            let b = hash(i, 52, 0).powi(3);
            let (a, col) = (0.12 + 0.55 * b, mixc(star, [1.0, 1.0, 1.0], hash(i, 53, 0) * 0.5));
            [hash(i, 50, 0) * w, hash(i, 51, 0) * h, if b > 0.6 { 1.6 } else { 1.0 }, col[0] * a, col[1] * a, col[2] * a].map(|v| v as f32)
        })
        .collect();

    // ---- the dark: everything inside the disk's bent inner edge, as a fan of triangles ----
    let mut outline = Vec::new();
    for i in 0..256 {
        let Some((x, y, _)) = place.project(&lens, R_IN * 1.01, i as f64 / 256.0 * TAU) else { continue };
        let (mut dx, mut dy) = (x - place.cx, y - place.cy);
        let d = dx.hypot(dy);
        if d < shadow_px {
            dx *= shadow_px / d.max(1e-9);
            dy *= shadow_px / d.max(1e-9);
        }
        outline.push([(place.cx + dx) as f32, (place.cy + dy) as f32]);
    }
    let centre = [place.cx as f32, place.cy as f32];
    let mut dark: Vec<[f32; 2]> = Vec::new();
    for i in 0..outline.len() {
        dark.extend([centre, outline[i], outline[(i + 1) % outline.len()]]);
    }
    let far: Vec<(f64, f64)> = (0..=96).filter_map(|i| place.project(&lens, R_IN * 1.01, 0.03 + i as f64 / 96.0 * (PI - 0.06))).map(|p| (p.0, p.1)).collect();

    // the CPU draws less while it animates (DEC-2); a still (one frame) draws it all
    let lighter = gpu.is_none() && !opts.contains_key("still");
    let draws = match gpu {
        Some(gpu) => Draws::Gpu(Box::new(gpu_side(gpu, to, w, h, &lens, &orbits, &stars, &dark))),
        None => {
            // fewer orbits on the CPU (sweep): every n-th, a bit more than n times as bright
            let (n, light) = if lighter { (view.cpu_every, view.cpu_light) } else { (1, 1.0) };
            let fewer = orbits.iter().step_by(n).map(|o| {
                let mut o = *o;
                o[2] *= light;
                o
            });
            Draws::Cpu(Box::new(cpu::Pictures::new(to, w, h, fewer.collect(), &stars, &dark)))
        }
    };
    Box::new(Trails {
        view,
        ring_col: mixc(heat(0.95), [1.0, 1.0, 1.0], 0.3),
        glow: opts.get("glow").is_none_or(|g| g != "0"),
        lighter,
        lens,
        place,
        dpr: to.dpr,
        far,
        draws,
        angles: [None; 8],
        gone: Vec::new(),
        known: Vec::new(),
        last: None,
    })
}

/// The graphics card's buffers, pictures and pipelines for the trails
#[allow(clippy::too_many_arguments)]
fn gpu_side(gpu: &Gpu, to: Target, w: f64, h: f64, lens: &Lens, orbits: &[[f32; 13]], stars: &[[f32; 6]], dark: &[[f32; 2]]) -> GpuTrails {
    let device = gpu.device;
    let module = shader(gpu, "black hole trails", &[include_str!("../common.wgsl"), include_str!("trails.wgsl")]);
    let buffer = |label, bytes: &[u8], usage| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: bytes, usage });
    let orbit_buf = buffer("orbits", bytemuck::cast_slice(orbits), wgpu::BufferUsages::VERTEX);
    let star_buf = buffer("stars", bytemuck::cast_slice(stars), wgpu::BufferUsages::VERTEX);
    let dark_buf = buffer("the dark", bytemuck::cast_slice(dark), wgpu::BufferUsages::VERTEX);
    let over_buf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("reactions"), size: (MOST_OVER * size_of::<OverVertex>()) as u64, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let numbers = device.create_buffer(&wgpu::BufferDescriptor { label: Some("numbers"), size: SLOT * 8, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let lens_tex = device.create_texture_with_data(
        gpu.queue,
        &wgpu::TextureDescriptor {
            label: Some("lens table"),
            size: wgpu::Extent3d { width: NPHI as u32, height: NR as u32, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        Default::default(),
        bytemuck::cast_slice(&lens.tab),
    );
    // the picture at CSS size, and the glow's two quarter-size buffers
    // (8 bits: half floats left blocky patches in the glow)
    let inner = wgpu::TextureFormat::Rgba8Unorm;
    let (pw, ph) = ((w.round() as u32).max(1), (h.round() as u32).max(1));
    let texture = |label, width: u32, height: u32, samples: u32| {
        let usage = if samples > 1 { wgpu::TextureUsages::RENDER_ATTACHMENT } else { wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING };
        device
            .create_texture(&wgpu::TextureDescriptor { label: Some(label), size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: samples, dimension: wgpu::TextureDimension::D2, format: inner, usage, view_formats: &[] })
            .create_view(&Default::default())
    };
    let many = texture("picture, 4 samples", pw, ph, 4);
    let pic = texture("picture", pw, ph, 1);
    let glows = [texture("glow", pw.div_ceil(4), ph.div_ceil(4), 1), texture("glow", pw.div_ceil(4), ph.div_ceil(4), 1)];

    // group 0: this draw's numbers (read at a different place for each draw) and the lens table
    let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("trails"),
        entries: &[
            wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: wgpu::BufferSize::new(64) }, count: None },
            wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::VERTEX, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
        ],
    });
    let scene_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("trails"),
        layout: &scene_layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &numbers, offset: 0, size: wgpu::BufferSize::new(64) }) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&lens_tex.create_view(&Default::default())) },
        ],
    });
    // group 1: a picture to read, smoothly
    let pic_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("a picture"),
        entries: &[
            wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
            wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
        ],
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
    let reads = |view: &wgpu::TextureView| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("a picture"),
            layout: &pic_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) }],
        })
    };
    let (pic_bind, glow_binds) = (reads(&pic), [reads(&glows[0]), reads(&glows[1])]);

    let only_scene = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("trails"), bind_group_layouts: &[Some(&scene_layout)], ..Default::default() });
    let with_pic = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("trails + picture"), bind_group_layouts: &[Some(&scene_layout), Some(&pic_layout)], ..Default::default() });
    // light adds up
    let one = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
    let add = Some(wgpu::BlendState { color: one, alpha: one });
    // drawn over what is there: colour already times alpha (alpha 0 adds)
    let over = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
    struct Pipe<'a> {
        label: &'static str,
        layout: &'a wgpu::PipelineLayout,
        vs: &'static str,
        fs: &'static str,
        buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
        topology: wgpu::PrimitiveTopology,
        format: wgpu::TextureFormat,
        blend: Option<wgpu::BlendState>,
        samples: u32,
    }
    let pipeline = |p: Pipe| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(p.label),
            layout: Some(p.layout),
            vertex: wgpu::VertexState { module: &module, entry_point: Some(p.vs), compilation_options: Default::default(), buffers: p.buffers },
            fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(p.fs), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: p.format, blend: p.blend, write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: wgpu::PrimitiveState { topology: p.topology, ..Default::default() },
            depth_stencil: None,
            multisample: wgpu::MultisampleState { count: p.samples, ..Default::default() },
            multiview_mask: None,
            cache: None,
        })
    };
    let orbit_attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x3, 2 => Float32x3, 3 => Float32x3];
    let orbit_layout = [Some(wgpu::VertexBufferLayout { array_stride: 52, step_mode: wgpu::VertexStepMode::Instance, attributes: &orbit_attrs })];
    let star_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
    let star_layout = [Some(wgpu::VertexBufferLayout { array_stride: 24, step_mode: wgpu::VertexStepMode::Instance, attributes: &star_attrs })];
    let dark_attrs = wgpu::vertex_attr_array![0 => Float32x2];
    let dark_layout = [Some(wgpu::VertexBufferLayout { array_stride: 8, step_mode: wgpu::VertexStepMode::Vertex, attributes: &dark_attrs })];
    let over_attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4, 2 => Float32x4, 3 => Float32];
    let over_layout = [Some(wgpu::VertexBufferLayout { array_stride: size_of::<OverVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &over_attrs })];
    let lines = wgpu::PrimitiveTopology::LineList;
    let tris = wgpu::PrimitiveTopology::TriangleList;
    let streaks = [
        pipeline(Pipe { label: "streaks, glow", layout: &only_scene, vs: "vs_streak", fs: "fs_lit", buffers: &orbit_layout, topology: lines, format: inner, blend: add, samples: 1 }),
        pipeline(Pipe { label: "streaks", layout: &only_scene, vs: "vs_streak", fs: "fs_lit", buffers: &orbit_layout, topology: lines, format: inner, blend: add, samples: 4 }),
    ];
    let star_pipe = pipeline(Pipe { label: "stars", layout: &only_scene, vs: "vs_star", fs: "fs_lit", buffers: &star_layout, topology: wgpu::PrimitiveTopology::TriangleStrip, format: inner, blend: add, samples: 4 });
    let dark_pipe = pipeline(Pipe { label: "the dark", layout: &only_scene, vs: "vs_dark", fs: "fs_lit", buffers: &dark_layout, topology: tris, format: inner, blend: None, samples: 4 });
    let blur_pipe = pipeline(Pipe { label: "blur", layout: &with_pic, vs: "vs_full", fs: "fs_blur", buffers: &[], topology: tris, format: inner, blend: None, samples: 1 });
    let add_pipe = pipeline(Pipe { label: "glow", layout: &with_pic, vs: "vs_full", fs: "fs_copy", buffers: &[], topology: tris, format: inner, blend: add, samples: 4 });
    let copy_pipe = pipeline(Pipe { label: "to the screen", layout: &with_pic, vs: "vs_full", fs: "fs_copy", buffers: &[], topology: tris, format: to.format, blend: None, samples: 1 });
    let over_pipe = pipeline(Pipe { label: "reactions", layout: &only_scene, vs: "vs_over", fs: "fs_over", buffers: &over_layout, topology: tris, format: to.format, blend: over, samples: 1 });

    GpuTrails {
        orbits: orbits.len() as u32,
        stars: stars.len() as u32,
        dark: dark.len() as u32,
        numbers,
        scene_bind,
        orbit_buf,
        star_buf,
        dark_buf,
        over_buf,
        streaks,
        star_pipe,
        dark_pipe,
        blur_pipe,
        add_pipe,
        copy_pipe,
        over_pipe,
        many,
        pic,
        glows,
        pic_bind,
        glow_binds,
    }
}

/// A trail or clump drawn over the picture
struct Extra {
    r: f64,
    head: f64,
    len: f64,
    colour: [f32; 3],
    a: f64,
    w: f64,
    clump: bool,
}

/// A rectangle as two triangles: its corners in px, each with its `local`
fn quad(out: &mut Vec<OverVertex>, corners: [([f32; 2], [f32; 2]); 4], len: f32, half: f32, col: [f32; 4], kind: f32) {
    for i in [0, 1, 2, 2, 1, 3] {
        let (p, l) = corners[i];
        out.push(OverVertex { p, local: [l[0], l[1], len, half], col, kind });
    }
}

impl Trails {
    fn lantern_r(i: usize) -> f64 {
        R_IN + 5.0 + SLOTS[i % SLOTS.len()] * 30.0
    }

    /// The reactions as triangles (CSS px)
    fn over(&self, extras: &[Extra], ring_col: Rgb, ring_a: f64) -> Vec<OverVertex> {
        let mut out = Vec::new();
        let (pl, lens) = (&self.place, &self.lens);
        // a message or a flash: the inner edge of the gas flares, over the top
        // of the hole (a soft wide ribbon under a thin bright one)
        if ring_a >= 0.01 && self.far.len() >= 2 {
            let col = |a: f64| [ring_col[0] as f32, ring_col[1] as f32, ring_col[2] as f32, a.clamp(0.0, 1.0) as f32];
            for (half, a) in [(3.5f32, ring_a * 0.25), (0.8, ring_a)] {
                let reach = half + 1.0;
                // each point's two edges, across the line's direction there
                let edges: Vec<([f32; 2], [f32; 2])> = (0..self.far.len())
                    .map(|i| {
                        let (a0, a1) = (self.far[i.saturating_sub(1)], self.far[(i + 1).min(self.far.len() - 1)]);
                        let (dx, dy) = (a1.0 - a0.0, a1.1 - a0.1);
                        let l = dx.hypot(dy).max(1e-6);
                        let (nx, ny) = ((-dy / l) as f32 * reach, (dx / l) as f32 * reach);
                        let (x, y) = (self.far[i].0 as f32, self.far[i].1 as f32);
                        ([x + nx, y + ny], [x - nx, y - ny])
                    })
                    .collect();
                for pair in edges.windows(2) {
                    quad(&mut out, [(pair[0].0, [0.0, reach]), (pair[0].1, [0.0, -reach]), (pair[1].0, [0.0, reach]), (pair[1].1, [0.0, -reach])], 0.0, half, col(a), 3.0);
                }
            }
        }
        for e in extras {
            let col = |a: f64| [e.colour[0], e.colour[1], e.colour[2], a.clamp(0.0, 1.0) as f32];
            const STEPS: usize = 40;
            let half = (e.w / 2.0) as f32;
            let reach = half + 1.0;
            let at = |s: usize| pl.project(lens, e.r, e.head - s as f64 / STEPS as f64 * e.len);
            for s in 0..STEPS {
                let (Some(p1), Some(p2)) = (at(s), at(s + 1)) else { continue };
                if pl.hidden(p1) || pl.hidden(p2) {
                    continue;
                }
                let (dx, dy) = ((p2.0 - p1.0) as f32, (p2.1 - p1.1) as f32);
                let len = dx.hypot(dy);
                if len < 1e-4 {
                    continue;
                }
                let (ux, uy) = (dx / len, dy / len);
                let corner = |along: f32, across: f32| ([p1.0 as f32 + ux * along - uy * across, p1.1 as f32 + uy * along + ux * across], [along, across]);
                quad(&mut out, [corner(-reach, reach), corner(-reach, -reach), corner(len + reach, reach), corner(len + reach, -reach)], len, half, col(e.a * (1.0 - s as f64 / STEPS as f64).powf(1.2)), 0.0);
            }
            if e.clump && let Some(p) = at(0) && !pl.hidden(p) {
                const R: f32 = 15.0;
                let (x, y) = (p.0 as f32, p.1 as f32);
                quad(&mut out, [([x - R, y - R], [-R, -R]), ([x + R, y - R], [R, -R]), ([x - R, y + R], [-R, R]), ([x + R, y + R], [R, R])], R, 0.0, col(e.a), 2.0);
            }
        }
        out.truncate(MOST_OVER);
        out
    }
}

impl Painter for Trails {
    fn paint(&mut self, gpu: &Gpu, target: &wgpu::TextureView, look: &Look) -> Option<String> {
        self.frame(&mut Out::Gpu(gpu, target), look)
    }
    fn paint_cpu(&mut self, frame: &mut Frame, look: &Look) -> Option<String> {
        self.frame(&mut Out::Cpu(frame), look)
    }
}

impl Trails {
    /// This frame's reactions, then the picture (on the card or the CPU), then the hover test
    fn frame(&mut self, out: &mut Out, look: &Look) -> Option<String> {
        let (t, now, apps) = (look.t, look.now, look.apps);
        let dt = self.last.map_or(0.0, |l| (now - l).clamp(0.0, 0.2));
        self.last = Some(now);
        let flash = (1.0 - apps.flash_age(now) / 0.8).max(0.0);
        let gain = self.view.gain * (1.0 + 1.2 * flash);

        // messages: a long bright trail in the app's colour; the ring flares in it
        let (mut ring_col, mut ring_a) = (self.ring_col, 0.5 * flash);
        let mut extras = Vec::new();
        for m in &apps.messages {
            // where it is: its own numbers, from the moment it came
            let k = (m.t0.to_bits() % 100_003) as i32;
            let (r, a0) = (R_IN + 2.0 + hash(k, 71, 0) * 10.0, hash(k, 72, 0) * TAU);
            let (age, tau) = (now - m.t0, (m.tau / 2.0).max(1.5));
            let on = sstep(0.0, 0.6, age) * (-(age - 0.6).max(0.0) / tau).exp();
            extras.push(Extra { r, head: a0 + t * SPEED * (R_IN / r).powf(1.5), len: 3.2, colour: m.colour, a: on, w: 2.4, clump: false });
            ring_col = mixc(ring_col, super::techy::rgb64(m.colour), on * 0.8);
            ring_a = ring_a.max(0.9 * on);
        }
        // waiting apps: a clump each, breathing, on a slow orbit
        for i in 0..8 {
            match apps.waiting.iter().find(|w| w.i == i) {
                Some(w) => {
                    let r = Self::lantern_r(i);
                    let a = self.angles[i].unwrap_or(hash((w.born.to_bits() % 100_003) as i32, 73 + i as i32, 0) * TAU) + dt * 0.1 * (R_IN / r).powf(1.5);
                    self.angles[i] = Some(a);
                    extras.push(Extra { r, head: a, len: 1.4, colour: w.colour, a: 0.8 + 0.2 * (t * 2.2 + i as f64).sin(), w: 2.2, clump: true });
                }
                None => {
                    // once seen it fades where it is
                    if let (Some(a), Some(l)) = (self.angles[i], apps.leaving.iter().find(|l| l.i == i && !self.known.contains(&l.t0.to_bits()))) {
                        self.gone.push(Gone { colour: l.colour, r: Self::lantern_r(i), a, t0: l.t0, i });
                    }
                    self.angles[i] = None;
                }
            }
        }
        self.known = apps.leaving.iter().map(|l| l.t0.to_bits()).collect();
        self.gone.retain(|g| now - g.t0 < 1.5);
        for g in &self.gone {
            let fade = 1.0 - sstep(0.0, 1.5, now - g.t0);
            extras.push(Extra { r: g.r, head: g.a, len: 1.4, colour: g.colour, a: (0.8 + 0.2 * (t * 2.2 + g.i as f64).sin()) * fade, w: 2.2, clump: true });
        }
        let over = self.over(&extras, ring_col, ring_a);
        let pl = &self.place;
        match (&mut self.draws, out) {
            (Draws::Gpu(g), Out::Gpu(gpu, target)) => g.draw(gpu, target, pl, t, gain, self.glow, self.dpr, &over),
            (Draws::Cpu(c), Out::Cpu(frame)) => {
                // animating on the CPU: no glow, brighter lines in its place (if the glow is on)
                let (gain, glow) = if self.lighter && self.glow { (gain * CPU_NO_GLOW, false) } else { (gain, self.glow) };
                c.draw(frame, &self.lens, pl, t, gain, glow, &over)
            }
            _ => {}
        }

        // the waiting app whose clump the cursor is on (within 18 px)
        let (x, y) = look.cursor?;
        apps.waiting
            .iter()
            .find(|w| self.angles.get(w.i).copied().flatten().and_then(|a| pl.project(&self.lens, Self::lantern_r(w.i), a)).is_some_and(|p| (x as f64 - p.0).hypot(y as f64 - p.1) < 18.0))
            .map(|w| w.source.clone())
    }
}

impl GpuTrails {
    /// The frame's passes on the graphics card (glow, picture, to the screen, reactions over it)
    #[allow(clippy::too_many_arguments)]
    fn draw(&self, gpu: &Gpu, target: &wgpu::TextureView, pl: &Place, t: f64, gain: f64, glow: bool, dpr: f32, over: &[OverVertex]) {
        gpu.queue.write_buffer(&self.over_buf, 0, bytemuck::cast_slice(over));

        // ---- the numbers of each draw, one slot each ----
        let head = [[pl.w, pl.h, pl.cx, pl.cy].map(|v| v as f32), [pl.se, pl.ce, pl.roll_c, pl.roll_s].map(|v| v as f32)];
        let run = |gain: f64, pass: f32| [pl.scale as f32, t as f32, gain as f32, pass];
        // slots: glow behind, glow in front, blur across, blur down, behind, in front + glow, to the screen
        let slots: [[[f32; 4]; 4]; 7] = [
            [head[0], head[1], run(gain * GLOW_SOURCE as f64, 0.0), [0.0; 4]],
            [head[0], head[1], run(gain * GLOW_SOURCE as f64, 1.0), [0.0; 4]],
            [head[0], head[1], [0.0; 4], [1.0, 0.0, 0.0, 1.0]],
            [head[0], head[1], [0.0; 4], [0.0, 1.0, 0.0, 1.0]],
            [head[0], head[1], run(gain, 0.0), [0.0, 0.0, 0.0, 1.0]],
            [head[0], head[1], run(gain, 1.0), [0.0, 0.0, GLOW, 1.0]],
            [head[0], head[1], [0.0; 4], [0.0, 0.0, 1.0, dpr]],
        ];
        let mut block = vec![0f32; (SLOT as usize / 4) * slots.len()];
        for (k, s) in slots.iter().enumerate() {
            block[k * 64..k * 64 + 16].copy_from_slice(bytemuck::cast_slice(s));
        }
        gpu.queue.write_buffer(&self.numbers, 0, bytemuck::cast_slice(&block));

        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let begin = |encoder: &'_ mut wgpu::CommandEncoder, view: &wgpu::TextureView, resolve: Option<&wgpu::TextureView>| {
            encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: None,
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: resolve, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                })
                .forget_lifetime()
        };
        let slot = |pass: &mut wgpu::RenderPass, k: u32| pass.set_bind_group(0, &self.scene_bind, &[k * SLOT as u32]);
        let streaks = |pass: &mut wgpu::RenderPass, which: usize, k: u32| {
            pass.set_pipeline(&self.streaks[which]);
            slot(pass, k);
            pass.set_vertex_buffer(0, self.orbit_buf.slice(..));
            pass.draw(0..SEGS * 2, 0..self.orbits);
        };
        if glow {
            // the glow's source, a quarter the size, then blurred both ways
            {
                let mut pass = begin(&mut encoder, &self.glows[0], None);
                streaks(&mut pass, 0, 0);
                streaks(&mut pass, 0, 1);
            }
            for (from, to, k) in [(0, 1, 2), (1, 0, 3)] {
                let mut pass = begin(&mut encoder, &self.glows[to], None);
                pass.set_pipeline(&self.blur_pipe);
                slot(&mut pass, k);
                pass.set_bind_group(1, &self.glow_binds[from], &[]);
                pass.draw(0..3, 0..1);
            }
        }
        {
            let mut pass = begin(&mut encoder, &self.many, Some(&self.pic));
            pass.set_pipeline(&self.star_pipe);
            slot(&mut pass, 4);
            pass.set_vertex_buffer(0, self.star_buf.slice(..));
            pass.draw(0..4, 0..self.stars);
            streaks(&mut pass, 1, 4);
            // the dark covers what's behind it
            if self.dark > 0 {
                pass.set_pipeline(&self.dark_pipe);
                pass.set_vertex_buffer(0, self.dark_buf.slice(..));
                pass.draw(0..self.dark, 0..1);
            }
            streaks(&mut pass, 1, 5);
            if glow {
                pass.set_pipeline(&self.add_pipe);
                pass.set_bind_group(1, &self.glow_binds[0], &[]);
                pass.draw(0..3, 0..1);
            }
        }
        {
            // onto the screen, stretched to its pixels; the reactions over it all
            let mut pass = begin(&mut encoder, target, None);
            pass.set_pipeline(&self.copy_pipe);
            slot(&mut pass, 6);
            pass.set_bind_group(1, &self.pic_bind, &[]);
            pass.draw(0..3, 0..1);
            if !over.is_empty() {
                pass.set_pipeline(&self.over_pipe);
                pass.set_vertex_buffer(0, self.over_buf.slice(..));
                pass.draw(0..over.len() as u32, 0..1);
            }
        }
        gpu.queue.submit([encoder.finish()]);
    }
}
