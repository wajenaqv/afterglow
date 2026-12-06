//! Wallpapers drawn off screen at any size (WS5-2): what Settings' saved
//! stills, previews and the corners page's picture are made from, instead of
//! the web wallpapers.
//!
//!   Offscreen::still     one frame of a wallpaper with its options, at a size,
//!                        display scale and moment, as RGBA bytes
//!   Offscreen::preview   a wallpaper kept drawing at card size: each `frame`
//!                        is the next moment, without making the painter again
//!
//! Who draws: the graphics card (a device of its own, `headless::Headless`,
//! made the first time it's needed, or the walls' own with `on_walls`) or the CPU renderer (`cpu`, WS1) for the
//! wallpapers that have a CPU version. The wallpaper's own `render` option
//! picks, as Settings → performance → Rendering does for the walls:
//!
//!   render=gpu   the graphics card
//!   render=cpu   the CPU, when this wallpaper (and look) has a CPU version;
//!                the graphics card otherwise (a picture is better than none)
//!   otherwise    the graphics card, unless there is no usable one (none, or
//!                only the software adapter) and there is a CPU version
//!
//! Both give the same picture within the picture tests' measure.

use crate::apps::Apps;
use crate::cpu::{Frame, unpack};
use crate::headless::{self, Headless, Picture};
use crate::scenes::{self, Look, Opts, Painter, Scene, Target};

/// What drew a picture
#[derive(Clone, Debug, PartialEq)]
pub enum Drawn {
    /// the graphics card, by name
    Gpu(String),
    Cpu,
}

/// A picture drawn off screen
pub struct Shot {
    pub w: u32,
    pub h: u32,
    /// red, green, blue, alpha (always 255), row by row
    pub rgba: Vec<u8>,
    pub on: Drawn,
}

/// The off-screen renderer. Cheap to make: the graphics device is made the
/// first time a picture needs it, and kept for the next ones.
#[derive(Default)]
pub struct Offscreen {
    gpu: Option<Result<Headless, String>>,
}

impl Offscreen {
    pub fn new() -> Offscreen {
        Offscreen::default()
    }

    /// An off-screen renderer on a graphics device that already exists
    pub fn with(gpu: Headless) -> Offscreen {
        Offscreen { gpu: Some(Ok(gpu)) }
    }

    /// On the walls' graphics device while they have one (`ShareWalls`), else
    /// on the CPU only: Settings' pictures never make a second device, which
    /// costs ~300 MB (WS5-1, DEC-3)
    pub fn on_walls() -> Offscreen {
        let walls = WALLS.lock().unwrap_or_else(|e| e.into_inner()).clone();
        Offscreen { gpu: Some(walls.ok_or_else(|| "the wallpapers aren't drawn on the graphics card now".to_string())) }
    }

    /// The graphics device, made now if it isn't yet
    pub fn headless(&mut self) -> Result<&Headless, String> {
        self.gpu.get_or_insert_with(Headless::new).as_ref().map_err(String::clone)
    }

    /// The largest picture the graphics card draws, a side
    fn gpu_max(&mut self) -> u32 {
        self.headless().map_or(0, |h| h.device.limits().max_texture_dimension_2d)
    }

    /// Who draws `scene` with `opts` at `w` x `h` (see the top of this file)
    fn choose(&mut self, scene: &Scene, opts: &Opts, w: u32, h: u32) -> Result<Use, String> {
        let cpu = cpu_can_draw(scene.name, opts);
        let wants = opts.get("render").map(String::as_str);
        if wants == Some("cpu") && cpu {
            return Ok(Use::Cpu);
        }
        let usable = match self.headless() {
            Ok(g) => Ok(!g.software),
            Err(e) => Err(e),
        };
        let fits = w.max(h) <= self.gpu_max();
        match usable {
            Ok(true) if fits => Ok(Use::Gpu),
            _ if cpu && wants != Some("gpu") => Ok(Use::Cpu),
            Ok(_) if fits => Ok(Use::Gpu),
            Ok(_) => Err(format!("{w}x{h} is larger than the graphics card draws ({} px a side) and {} has no CPU version", self.gpu_max(), scene.name)),
            Err(e) => Err(format!("{e}, and {} has no CPU version", scene.name)),
        }
    }

    /// One frame of wallpaper `name` with `opts`, `w` x `h` px at display
    /// scale `dpr`, at scene time `t` (seconds; the walls start at 20), as
    /// the web's still mode draws it: a wallpaper that fades in shows its whole
    /// picture at once, and no app is waiting.
    pub fn still(&mut self, name: &str, opts: &Opts, w: u32, h: u32, dpr: f32, t: f64) -> Result<Shot, String> {
        let mut opts = opts.clone();
        opts.insert("still".into(), "1".into());
        let mut preview = self.preview(name, &opts, w, h, dpr)?;
        let mut rgba = Vec::new();
        preview.frame(self, t, &mut rgba);
        Ok(Shot { w, h, rgba, on: preview.on })
    }

    /// Wallpaper `name` with `opts` kept drawing at `w` x `h` px, display
    /// scale `dpr` (for a card in Settings: draw its frames with `frame`)
    pub fn preview(&mut self, name: &str, opts: &Opts, w: u32, h: u32, dpr: f32) -> Result<Preview, String> {
        let scene = scenes::by_name(name).ok_or_else(|| format!("no native wallpaper called {name}"))?;
        if w == 0 || h == 0 {
            return Err(format!("a picture {w}x{h} px has nothing in it"));
        }
        let to = target(w, h, dpr);
        // a wallpaper that panics while it's made comes back as an error, not a crash
        let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<Preview, String> {
            Ok(match self.choose(scene, opts, w, h)? {
                Use::Cpu => {
                    let painter = scene.make_cpu(to, opts).ok_or("no CPU version")?;
                    Preview { painter, out: Out::Cpu(Frame::new(w as usize, h as usize)), apps: Apps::default(), w, h, on: Drawn::Cpu }
                }
                Use::Gpu => {
                    let g = self.headless()?;
                    let painter = (scene.make)(&g.gpu(), to, opts);
                    let picture = g.picture(w, h);
                    let row = (w * 4).div_ceil(256) * 256;
                    let buffer = g.device.create_buffer(&wgpu::BufferDescriptor { label: Some("offscreen read"), size: (row * h) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
                    Preview { painter, out: Out::Gpu { picture, buffer, row }, apps: Apps::default(), w, h, on: Drawn::Gpu(g.name.clone()) }
                }
            })
        }));
        made.unwrap_or_else(|_| Err(format!("{name} panicked while it was being made")))
    }
}

/// The walls' device, while they draw on the graphics card
static WALLS: std::sync::Mutex<Option<Headless>> = std::sync::Mutex::new(None);

/// While this lives, `Offscreen::on_walls` draws on the walls' device (made
/// by wall.rs / wall_macos.rs when they open on the graphics card)
pub struct ShareWalls;
impl ShareWalls {
    pub fn new(gpu: Headless) -> ShareWalls {
        *WALLS.lock().unwrap_or_else(|e| e.into_inner()) = Some(gpu);
        ShareWalls
    }
}
impl Drop for ShareWalls {
    fn drop(&mut self) {
        *WALLS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// Can wallpaper `name` with `opts` be drawn on the CPU (WS1)? On every system,
/// unlike the walls (wall.rs `cpu_can_draw`, Windows only)
pub fn cpu_can_draw(name: &str, opts: &Opts) -> bool {
    scenes::by_name(name).is_some_and(|s| s.cpu.is_some() && s.make_cpu(target(4, 4, 1.0), opts).is_some())
}

enum Use {
    Gpu,
    Cpu,
}

fn target(w: u32, h: u32, dpr: f32) -> Target {
    Target { format: headless::FORMAT, px_w: w, px_h: h, dpr }
}

/// A wallpaper kept drawing off screen (`Offscreen::preview`)
pub struct Preview {
    painter: Box<dyn Painter>,
    out: Out,
    /// waiting apps and messages shown in it (none unless set)
    pub apps: Apps,
    pub w: u32,
    pub h: u32,
    pub on: Drawn,
}

enum Out {
    Gpu { picture: Picture, buffer: wgpu::Buffer, row: u32 },
    Cpu(Frame),
}

impl Preview {
    /// Draw the moment `t` (scene seconds) into `rgba` (made w x h x 4 bytes,
    /// red, green, blue, alpha). `off` must be the renderer that made it.
    pub fn frame(&mut self, off: &mut Offscreen, t: f64, rgba: &mut Vec<u8>) {
        self.draw(off, t);
        let (w, h) = (self.w as usize, self.h as usize);
        rgba.resize(w * h * 4, 255);
        match &mut self.out {
            Out::Cpu(frame) => {
                for (o, &p) in rgba.chunks_exact_mut(4).zip(&frame.px) {
                    let [r, g, b] = unpack(p);
                    o.copy_from_slice(&[r, g, b, 255]);
                }
            }
            Out::Gpu { picture, buffer, row } => {
                let Ok(g) = off.headless() else { return };
                let mut encoder = g.device.create_command_encoder(&Default::default());
                encoder.copy_texture_to_buffer(
                    picture.texture.as_image_copy(),
                    wgpu::TexelCopyBufferInfo { buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(*row), rows_per_image: None } },
                    wgpu::Extent3d { width: self.w, height: self.h, depth_or_array_layers: 1 },
                );
                g.queue.submit([encoder.finish()]);
                buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("reading the picture back"));
                g.device.poll(wgpu::PollType::wait_indefinitely()).expect("waiting for the picture");
                {
                    let data = buffer.slice(..).get_mapped_range().expect("the picture's bytes");
                    for y in 0..h {
                        let from = y * *row as usize;
                        rgba[y * w * 4..(y + 1) * w * 4].copy_from_slice(&data[from..from + w * 4]);
                    }
                }
                buffer.unmap();
            }
        }
    }

    /// The wallpaper's own hue, if it picks one (the big jellyfish): the
    /// corner clock matches it
    pub fn hue(&self) -> Option<usize> {
        self.painter.hue()
    }

    /// Draw the moment `t` and keep it where it was drawn (the graphics card's
    /// picture, or the CPU's frame), without reading it back
    pub fn draw(&mut self, off: &mut Offscreen, t: f64) {
        let look = Look { t, now: t - 20.0, apps: &self.apps, cursor: None };
        match &mut self.out {
            Out::Cpu(frame) => {
                self.painter.paint_cpu(frame, &look);
            }
            Out::Gpu { picture, .. } => {
                if let Ok(g) = off.headless() {
                    self.painter.paint(&g.gpu(), &picture.view, &look);
                }
            }
        }
    }
}

/// RGBA bytes as a PNG file's bytes
pub fn png(w: u32, h: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().and_then(|mut wr| wr.write_image_data(rgba)).map_err(|e| format!("the PNG couldn't be written: {e}"))?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(pairs: &[(&str, &str)]) -> Opts {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    /// The CPU path needs no graphics card: radar at a small and an odd size
    #[test]
    fn cpu_still_at_any_size() {
        let mut off = Offscreen::new();
        for (w, h) in [(320, 180), (333, 517)] {
            let shot = off.still("radar", &opts(&[("render", "cpu")]), w, h, 1.0, 30.0).unwrap();
            assert_eq!(shot.on, Drawn::Cpu);
            assert_eq!(shot.rgba.len(), (w * h * 4) as usize);
            assert!(shot.rgba.chunks(4).any(|p| p[0] > 0 || p[1] > 0 || p[2] > 0), "drew nothing at {w}x{h}");
        }
    }

    #[test]
    fn unknown_wallpapers_and_empty_sizes_are_errors() {
        let mut off = Offscreen::new();
        assert!(off.still("nope", &Opts::new(), 64, 64, 1.0, 30.0).is_err());
        assert!(off.still("radar", &opts(&[("render", "cpu")]), 0, 64, 1.0, 30.0).is_err());
    }

    /// With a graphics card: the same still on both renderers is the same
    /// picture by the picture tests' measure; a preview keeps drawing
    #[test]
    fn gpu_and_cpu_agree() {
        let mut off = Offscreen::new();
        if off.headless().is_err() {
            eprintln!("no graphics card here: only the CPU was tried");
            return;
        }
        let (w, h) = (640, 360);
        let gpu = off.still("radar", &opts(&[("render", "gpu")]), w, h, 1.0, 30.0).unwrap();
        let cpu = off.still("radar", &opts(&[("render", "cpu")]), w, h, 1.0, 30.0).unwrap();
        assert!(matches!(gpu.on, Drawn::Gpu(_)));
        let (a, b) = (headless::measure(&gpu.rgba, w, h), headless::measure(&cpu.rgba, w, h));
        assert!((a.light / b.light - 1.0).abs() < 0.03, "light {} vs {}", a.light, b.light);
        // a wallpaper without a CPU version is drawn on the graphics card even when CPU is asked for
        // (whichever has none yet: WS1 keeps adding them)
        if let Some(name) = crate::scenes::ALL.iter().map(|s| s.name).find(|n| !cpu_can_draw(n, &Opts::new())) {
            assert!(matches!(off.still(name, &opts(&[("render", "cpu")]), 64, 64, 1.0, 30.0).unwrap().on, Drawn::Gpu(_)));
        }
        let mut p = off.preview("satin", &Opts::new(), 192, 108, 1.0).unwrap();
        let (mut one, mut two) = (Vec::new(), Vec::new());
        p.frame(&mut off, 30.0, &mut one);
        p.frame(&mut off, 31.0, &mut two);
        assert_eq!(one.len(), 192 * 108 * 4);
        assert_ne!(one, two, "the preview moved on");
    }

    /// Settings' pictures use the walls' device or the CPU, and never make a
    /// device of their own
    #[test]
    fn on_walls_never_makes_a_device() {
        let gpu_only = crate::scenes::ALL.iter().map(|s| s.name).find(|n| !cpu_can_draw(n, &Opts::new()));
        // no walls on the graphics card: CPU versions draw, the rest can't
        let mut off = Offscreen::on_walls();
        assert_eq!(off.still("radar", &Opts::new(), 64, 36, 1.0, 30.0).unwrap().on, Drawn::Cpu);
        if let Some(name) = gpu_only {
            assert!(off.still(name, &Opts::new(), 64, 36, 1.0, 30.0).is_err());
        }
        // walls open: their device draws, until they close
        let Ok(walls) = Headless::new() else { return };
        let shared = ShareWalls::new(walls.clone());
        let mut off = Offscreen::on_walls();
        assert!(off.headless().is_ok_and(|g| g.device == walls.device), "drew on another device");
        assert!(matches!(off.still("radar", &Opts::new(), 64, 36, 1.0, 30.0).unwrap().on, Drawn::Gpu(_)));
        drop(shared);
        assert!(Offscreen::on_walls().headless().is_err());
    }

    #[test]
    fn png_round_trips() {
        let px: Vec<u8> = (0..4 * 3 * 4).map(|i| i as u8).collect();
        let bytes = png(4, 3, &px).unwrap();
        assert!(bytes.starts_with(b"\x89PNG"));
    }
}
