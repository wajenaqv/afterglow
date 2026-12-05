//! The wallpaper windows on Windows: one borderless window per monitor behind
//! the desktop icons (or ordinary windows, for trying things), all drawn by one
//! thread on one graphics device. The app talks to that thread through a
//! channel (`Walls::send`), and is asked things through `Calls` (the cursor
//! rested on a waiting app; what a hover corner would do, and doing it).
//!
//! What sits in a monitor's corners (clock, hover corners, now-playing card,
//! OLED care: `overlay`) is laid over each frame. With none of it switched on
//! a wallpaper is drawn straight to the screen. Otherwise a monitor that is
//! paused, or shifted by OLED care, keeps the wallpaper as a picture of its
//! own, so the corners can change over a wallpaper that stands still.
//!
//! A thread of its own, because a window's messages must be read on the thread
//! that made it, and drawing must not wait for the app's main thread.
//!
//! Never a crash and never a black desktop: whatever stops the walls (no
//! graphics card, a window that can't be made, the device lost, a panic in a
//! wallpaper) ends the thread with a reason in its `Status`, and the app
//! decides what to draw instead (src-tauri/src/nativewall.rs `watch`).
//! `AFTERGLOW_FAIL` forces each of those for testing (`forced`).

use crate::apps::{Apps, Reaction};
use crate::gpu::Gpu;
use crate::overlay::{Overlay, View, quads::Tex};
pub use crate::overlay::Calls;
use crate::scenes::{self, Look, Opts, Painter, Scene, Target};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, w};

/// A monitor: where it is on the virtual screen and its size, physical px
#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    /// its display scale (1.0 = 100%): characters keep their size in CSS px
    pub scale: f32,
}

pub enum Msg {
    Reaction(Reaction),
    /// the cursor over the bare desktop: which monitor, CSS px (physical / scale) from its top-left; None = not over it.
    /// And whether Ctrl is held (for corners that need it).
    Cursor(Option<(usize, f32, f32)>, bool),
    /// something the web version's host page hears as an event: "clock", "hover",
    /// "nowplaying", "nowplaying-prefs", "oled", with the same JSON
    Event(String, serde_json::Value),
    /// per monitor: stop drawing it (covered, fullscreen app, battery ...)
    Paused(Vec<bool>),
    /// show another wallpaper
    Scene(String, Opts),
    Fps(u32),
    Quit,
}

pub struct Options {
    pub scene: String,
    /// the wallpaper's own options (tint ...)
    pub opts: Opts,
    pub monitors: Vec<Rect>,
    /// false: ordinary windows that read the cursor themselves (for trying things)
    pub behind_icons: bool,
    pub fps: u32,
    /// print frame time and memory every 5 s
    pub stats: bool,
}

/// How the walls are doing
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// making the windows and the graphics device
    Starting,
    /// drawing; the graphics card's name
    Running(String),
    /// the thread has ended: why ("" = told to quit), and whether it had been drawing
    Ended { reason: String, ran: bool },
}

/// AFTERGLOW_FAIL=<what>[,<what>…] makes one step fail on purpose, to test what
/// the app does then. What can fail:
///   adapter        no graphics adapter at all
///   software-only  only Windows' software adapter (a PC without a graphics card)
///   device         the graphics device can't be made
///   layer          the desktop's wallpaper layer (WorkerW) isn't there
///   window         a wallpaper window can't be made
///   surface        a window can't be drawn into
///   panic-start    a wallpaper panics while it's being made
///   panic          a wallpaper panics 3 s into drawing
///   lost           the graphics device is lost 3 s into drawing
pub fn forced(what: &str) -> bool {
    static LIST: OnceLock<Vec<String>> = OnceLock::new();
    LIST.get_or_init(|| std::env::var("AFTERGLOW_FAIL").unwrap_or_default().split(',').map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()).collect())
        .iter()
        .any(|w| w == what)
}

pub struct Walls {
    tx: Sender<Msg>,
    thread: Option<std::thread::JoinHandle<()>>,
    status: Arc<Mutex<Status>>,
}

impl Walls {
    /// Start the walls' thread: it makes the windows and starts drawing.
    /// `calls`: what the walls ask of the app. Returns at once; how it went
    /// shows in `status` (or wait for it with `wait_ready`). Err only when
    /// there is no such wallpaper or no thread could be started.
    pub fn open(options: Options, calls: Calls) -> Result<Walls, String> {
        let scene = scenes::by_name(&options.scene).ok_or_else(|| format!("no native wallpaper called {}", options.scene))?;
        let (tx, rx) = mpsc::channel();
        let status = Arc::new(Mutex::new(Status::Starting));
        let shared = status.clone();
        let thread = std::thread::Builder::new()
            .name("afterglow walls".into())
            .spawn(move || {
                // A panic anywhere in here (a wallpaper's bug) ends only this
                // thread, with its message as the reason: the app carries on.
                // The thread's windows go with it (Windows destroys a thread's
                // windows when it ends).
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(options, scene, rx, calls, &shared)));
                let reason = match result {
                    Ok(Ok(())) => String::new(),
                    Ok(Err(e)) => e,
                    Err(payload) => format!("panic: {}", panic_text(&payload)),
                };
                let mut st = shared.lock().unwrap_or_else(|p| p.into_inner());
                let ran = matches!(*st, Status::Running(_));
                *st = Status::Ended { reason, ran };
            })
            .map_err(|e| format!("starting the walls' thread: {e}"))?;
        Ok(Walls { tx, thread: Some(thread), status })
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// Wait (at most `timeout`) until the walls draw or have failed. Ok: the graphics card's name
    pub fn wait_ready(&self, timeout: Duration) -> Result<String, String> {
        let until = Instant::now() + timeout;
        loop {
            match self.status() {
                Status::Running(card) => return Ok(card),
                Status::Ended { reason, .. } => return Err(if reason.is_empty() { "closed".into() } else { reason }),
                Status::Starting if Instant::now() >= until => return Err("timed out starting".into()),
                Status::Starting => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    }

    pub fn send(&self, msg: Msg) {
        let _ = self.tx.send(msg); // the thread is gone: nothing to tell
    }

    /// Close the windows and wait for the thread to end
    pub fn close(mut self) {
        self.send(Msg::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }

    /// Still drawing? (false once an ordinary window was closed)
    pub fn is_open(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }

    /// Wait until the windows are closed (an ordinary window's close button)
    pub fn wait(mut self) {
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// A panic's message, as far as it can be read
fn panic_text(payload: &Box<dyn std::any::Any + Send>) -> String {
    payload.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| payload.downcast_ref::<String>().cloned()).unwrap_or_else(|| "(no message)".into())
}

/// How long the cursor rests on a waiting app before it counts as seen
const REST: Duration = Duration::from_millis(800);

/// One monitor's window and what draws into it
struct Monitor {
    hwnd: HWND,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    target: Target,
    painter: Box<dyn Painter>,
    /// the wallpaper as a picture (while paused with corners on, or with OLED care): what to draw it into, and to lay it into a frame
    picture: Option<(wgpu::TextureView, Tex)>,
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_DESTROY {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

/// The WorkerW behind the desktop icons (src-tauri/src/platform/windows.rs)
fn wallpaper_layer() -> Option<HWND> {
    unsafe {
        let progman = FindWindowW(w!("Progman"), PCWSTR::null()).ok()?;
        let mut result = 0usize;
        SendMessageTimeoutW(progman, 0x052C, WPARAM(0xD), LPARAM(0x1), SMTO_NORMAL, 1000, Some(&mut result));
        let mut found = HWND::default();
        let _ = EnumWindows(Some(find_worker), LPARAM(&mut found as *mut HWND as isize));
        if !found.is_invalid() {
            return Some(found);
        }
        FindWindowExW(Some(progman), None, w!("WorkerW"), PCWSTR::null()).ok()
    }
}
unsafe extern "system" fn find_worker(top: HWND, out: LPARAM) -> BOOL {
    unsafe {
        if FindWindowExW(Some(top), None, w!("SHELLDLL_DefView"), PCWSTR::null()).is_ok() {
            if let Ok(worker) = FindWindowExW(None, Some(top), w!("WorkerW"), PCWSTR::null()) {
                *(out.0 as *mut HWND) = worker;
            }
        }
    }
    true.into()
}

/// This process's private memory and its memory in RAM right now, MB
pub fn memory_mb() -> (f64, f64) {
    unsafe {
        let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
        let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut c as *mut _ as *mut PROCESS_MEMORY_COUNTERS, size);
        (c.PrivateUsage as f64 / 1048576.0, c.WorkingSetSize as f64 / 1048576.0)
    }
}

pub fn instance() -> wgpu::Instance {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    // Direct3D 12; WGPU_BACKEND=vulkan|dx12|gl to try another
    desc.backends = wgpu::Backends::from_env().unwrap_or(wgpu::Backends::DX12);
    wgpu::Instance::new(desc)
}

/// The graphics card that drives the main screen. Drawing on another card
/// means every frame is copied across to it (measured: twice the graphics
/// memory and three times the load), so this one is used whatever its power.
/// Windows lists that card first; wgpu's cards are matched to it by their ids.
fn screen_adapter(instance: &wgpu::Instance) -> Option<wgpu::Adapter> {
    let (vendor, device) = unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let desc = factory.EnumAdapters1(0).ok()?.GetDesc1().ok()?;
        (desc.VendorId, desc.DeviceId)
    };
    pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12)).into_iter().find(|a| {
        let info = a.get_info();
        info.vendor == vendor && info.device == device
    })
}

/// A graphics device for drawing wallpapers, able to draw to `surface` if one is given.
///
/// Only a real graphics card counts: Windows' software adapter (WARP) is
/// refused, because drawing a wallpaper on it takes 5 to 13 cores at 1080p
/// (measured); a PC without a card gets the CPU renderer instead.
/// AFTERGLOW_GPU=software picks it anyway, for measuring.
pub fn device(instance: &wgpu::Instance, surface: Option<&wgpu::Surface>) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue), String> {
    const SOFTWARE_ONLY: &str = "no graphics card: only Windows' software adapter";
    let software = std::env::var("AFTERGLOW_GPU").is_ok_and(|v| v == "software");
    let soft = || pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12)).into_iter().find(|a| a.get_info().device_type == wgpu::DeviceType::Cpu);
    if forced("software-only") {
        return Err(format!("{SOFTWARE_ONLY} (AFTERGLOW_FAIL)"));
    }
    let adapter = if forced("adapter") {
        None
    } else if software {
        soft()
    } else {
        screen_adapter(instance).or_else(|| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::None,
                compatible_surface: surface,
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            }))
            .ok()
        })
    };
    let Some(adapter) = adapter else {
        return Err(if forced("adapter") { "no graphics adapter (AFTERGLOW_FAIL)".into() } else { "no graphics adapter".into() });
    };
    if adapter.get_info().device_type == wgpu::DeviceType::Cpu && !software {
        return Err(SOFTWARE_ONLY.into());
    }
    if forced("device") {
        return Err("the graphics device couldn't be made (AFTERGLOW_FAIL)".into());
    }
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("afterglow"),
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        ..Default::default()
    }))
    .map_err(|e| format!("the graphics device couldn't be made: {e}"))?;
    Ok((adapter, device, queue))
}

/// The walls' thread: make the windows, then draw until told to quit. Err:
/// why it can't draw (setup) or stopped drawing (the device lost).
fn run(options: Options, mut scene: &'static Scene, rx: Receiver<Msg>, calls: Calls, status: &Mutex<Status>) -> Result<(), String> {
    let Calls { seen: on_seen, state, act, toggle } = calls;
    let mut calls = Some((state, act, toggle));
    unsafe {
        let hinstance = GetModuleHandleW(None).map_err(|e| format!("module handle: {e}"))?;
        let class = w!("AfterGlowWall");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hinstance.into(), lpszClassName: class, ..Default::default() });
        let layer = if options.behind_icons {
            let found = if forced("layer") { None } else { wallpaper_layer() };
            Some(found.ok_or("the desktop's wallpaper layer (WorkerW) wasn't found")?)
        } else {
            None
        };
        // the layer's own coordinates start at the virtual screen's top-left
        let (vx, vy) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));

        let instance = instance();
        // windows made so far: destroyed again if a later step fails (surfaces first)
        let mut windows: Vec<(HWND, wgpu::Surface<'static>)> = Vec::new();
        let give_up = |windows: Vec<(HWND, wgpu::Surface<'static>)>, why: String| -> Result<(), String> {
            let hwnds: Vec<HWND> = windows.iter().map(|w| w.0).collect();
            drop(windows);
            for hwnd in hwnds {
                let _ = DestroyWindow(hwnd);
            }
            Err(why)
        };
        for (i, m) in options.monitors.iter().enumerate() {
            let (style, ex) = if layer.is_some() { (WS_POPUP, WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) } else { (WS_OVERLAPPEDWINDOW, WINDOW_EX_STYLE(0)) };
            let at = 60 + 40 * i as i32;
            let made = if forced("window") { Err(windows::core::Error::from_win32()) } else { CreateWindowExW(ex, class, w!("AfterGlow"), style, at, at, m.w as i32, m.h as i32, None, None, Some(hinstance.into()), None) };
            let hwnd = match made {
                Ok(hwnd) => hwnd,
                Err(e) => return give_up(windows, format!("a wallpaper window couldn't be made{}: {e}", if forced("window") { " (AFTERGLOW_FAIL)" } else { "" })),
            };
            if let Some(layer) = layer {
                let placed = SetParent(hwnd, Some(layer)).map(|_| ()).and_then(|_| SetWindowPos(hwnd, None, m.x - vx, m.y - vy, m.w as i32, m.h as i32, SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW));
                if let Err(e) = placed {
                    let _ = DestroyWindow(hwnd);
                    return give_up(windows, format!("a wallpaper window couldn't be put behind the icons: {e}"));
                }
            } else {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            // wgpu draws straight into the window: a swap chain on its HWND
            let Some(raw) = std::num::NonZeroIsize::new(hwnd.0 as isize) else {
                return give_up(windows, "a wallpaper window has no handle".into());
            };
            let mut handle = Win32WindowHandle::new(raw);
            handle.hinstance = std::num::NonZeroIsize::new(hinstance.0 as isize);
            let surface = if forced("surface") {
                Err("AFTERGLOW_FAIL".to_string())
            } else {
                instance
                    .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                        raw_display_handle: Some(RawDisplayHandle::Windows(WindowsDisplayHandle::new())),
                        raw_window_handle: RawWindowHandle::Win32(handle),
                    })
                    .map_err(|e| e.to_string())
            };
            match surface {
                Ok(surface) => windows.push((hwnd, surface)),
                Err(e) => {
                    let _ = DestroyWindow(hwnd);
                    return give_up(windows, format!("a wallpaper window can't be drawn into: {e}"));
                }
            }
        }

        let (adapter, device, queue) = match device(&instance, windows.first().map(|w| &w.1)) {
            Ok(d) => d,
            Err(e) => return give_up(windows, e),
        };
        // the device lost (driver update or crash, card removed): the walls end and the app decides what next
        let lost = Arc::new(AtomicBool::new(false));
        let flag = lost.clone();
        device.set_device_lost_callback(move |reason, _| {
            if reason != wgpu::DeviceLostReason::Destroyed {
                flag.store(true, Ordering::Relaxed);
            }
        });
        if options.stats {
            let info = adapter.get_info();
            println!("drawing {} on: {} ({:?}); device made: {:?} MB", scene.name, info.name, info.backend, memory_mb());
        }
        let mut opts = options.opts.clone();
        let mut monitors = Vec::new();
        for ((hwnd, surface), m) in windows.into_iter().zip(&options.monitors) {
            // the size we really got to draw in (the monitor's, if Windows won't say)
            let mut rect = Default::default();
            let (w, h) = if GetClientRect(hwnd, &mut rect).is_ok() { ((rect.right - rect.left).max(1) as u32, (rect.bottom - rect.top).max(1) as u32) } else { (m.w.max(1), m.h.max(1)) };
            let caps = surface.get_capabilities(&adapter);
            // plain bytes, not sRGB-encoded on write: the same numbers the web version puts on its canvas
            let Some(format) = caps.formats.iter().copied().find(|f| !f.is_srgb()).or(caps.formats.first().copied()) else {
                return Err("a wallpaper window offers no picture format to draw in".into());
            };
            let Some(mut config) = surface.get_default_config(&adapter, w, h) else {
                return Err("a wallpaper window can't be set up for drawing".into());
            };
            config.format = format;
            config.present_mode = wgpu::PresentMode::Fifo;
            config.desired_maximum_frame_latency = 1;
            surface.configure(&device, &config);
            let target = Target { format, px_w: w, px_h: h, dpr: m.scale.max(0.5) };
            if forced("panic-start") {
                panic!("a wallpaper panicked while being made (AFTERGLOW_FAIL=panic-start)");
            }
            let painter = (scene.make)(&Gpu { device: &device, queue: &queue }, target, &opts);
            monitors.push(Monitor { hwnd, surface, config, target, painter, picture: None });
        }
        let Some((state, act, toggle)) = calls.take() else { return Err("the app's calls are missing".into()) };
        let format = monitors.first().map_or(wgpu::TextureFormat::Bgra8Unorm, |m| m.target.format);
        let mut overlay = Overlay::new(Some(&Gpu { device: &device, queue: &queue }), format, monitors.len(), state, act, toggle);
        let tint_of = |opts: &Opts| opts.get("tint").cloned().unwrap_or_default();
        overlay.set_wall(scene.name, &tint_of(&opts));
        if options.stats {
            println!("{} monitor(s) ready: {:?} MB", monitors.len(), memory_mb());
        }
        *status.lock().unwrap_or_else(|p| p.into_inner()) = Status::Running(adapter.get_info().name);

        let start = Instant::now();
        let mut fps = options.fps;
        let rate = |fps: u32, scene: &Scene| Duration::from_secs_f64(1.0 / fps.clamp(1, scene.fps) as f64);
        let mut step = rate(fps, scene);
        let mut apps = Apps::default();
        let mut paused = vec![false; monitors.len()];
        let mut hidden_at = vec![0.0f64; monitors.len()];
        let mut cursor: Option<(usize, f32, f32)> = None;
        let mut ctrl = false;
        // the waiting app the cursor is on, and since when
        let mut resting: Option<(String, Instant)> = None;
        let (mut next, mut report, mut frames, mut busy) = (Instant::now(), Instant::now(), 0u32, Duration::ZERO);
        let mut msg = MSG::default();
        'run: loop {
            // what the app has to say
            loop {
                match rx.try_recv() {
                    Ok(Msg::Reaction(r)) => apps.on(r, start.elapsed().as_secs_f64()),
                    Ok(Msg::Cursor(c, held)) => (cursor, ctrl) = (c, held),
                    Ok(Msg::Event(name, value)) => overlay.event(&name, &value, start.elapsed().as_secs_f64()),
                    Ok(Msg::Paused(p)) => {
                        let now = start.elapsed().as_secs_f64();
                        for i in 0..monitors.len() {
                            let hide = p.get(i).copied().unwrap_or(false);
                            if hide && !paused[i] {
                                hidden_at[i] = now;
                            } else if !hide && paused[i] && now - hidden_at[i] >= 2.0 {
                                // the desktop is showing again: you're likely looking (echo)
                                apps.back(now);
                            }
                            paused[i] = hide;
                        }
                    }
                    Ok(Msg::Fps(f)) => {
                        fps = f;
                        step = rate(fps, scene);
                    }
                    Ok(Msg::Scene(name, new_opts)) => {
                        if let Some(s) = scenes::by_name(&name) {
                            scene = s;
                            opts = new_opts;
                            step = rate(fps, scene);
                            overlay.set_wall(scene.name, &tint_of(&opts));
                            for m in &mut monitors {
                                m.painter = (scene.make)(&Gpu { device: &device, queue: &queue }, m.target, &opts);
                                m.picture = None;
                            }
                        }
                    }
                    Ok(Msg::Quit) | Err(TryRecvError::Disconnected) => break 'run,
                    Err(TryRecvError::Empty) => break,
                }
            }
            // what Windows has to say
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    break 'run;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let began = Instant::now();
            let now = start.elapsed().as_secs_f64();
            if now > 3.0 && forced("panic") {
                panic!("a wallpaper panicked while drawing (AFTERGLOW_FAIL=panic)");
            }
            if lost.load(Ordering::Relaxed) || (now > 3.0 && forced("lost")) {
                // the windows go when the thread ends
                return Err(format!("the graphics device was lost{}", if forced("lost") { " (AFTERGLOW_FAIL)" } else { "" }));
            }
            let t = now + 20.0;
            apps.tidy(now);
            let mut over = None;
            let gpu = Gpu { device: &device, queue: &queue };
            let corners = overlay.active();
            if corners {
                overlay.tick(now);
            }
            let shift = overlay.shift();
            for (i, m) in monitors.iter_mut().enumerate() {
                let here = if options.behind_icons { cursor.filter(|c| c.0 == i).map(|c| (c.1, c.2)) } else { cursor_in(m.hwnd).map(|(x, y)| (x / m.target.dpr, y / m.target.dpr)) };
                let view = View { w: m.target.px_w as f32 / m.target.dpr, h: m.target.px_h as f32 / m.target.dpr, d: m.target.dpr };
                // the corners move along even over a paused wallpaper
                let changed = corners && overlay.frame(Some(&gpu), i, view, here, ctrl, paused[i], now);
                // a picture of the wallpaper is kept while it stands still under the corners, or is shifted
                let keep = corners && (paused[i] || overlay.oled());
                if !keep {
                    m.picture = None;
                }
                let fresh = keep && m.picture.is_none();
                if paused[i] && !changed && !fresh {
                    continue; // a paused monitor keeps its last picture and costs nothing
                }
                if fresh {
                    m.picture = Some(overlay.canvas(&gpu, m.target.format, m.target.px_w, m.target.px_h));
                }
                // the wallpaper hears the cursor where its own picture is (OLED care may have moved it)
                let look = Look { t, now, apps: &apps, cursor: here.map(|(x, y)| (x - shift.0 as f32, y - shift.1 as f32)) };
                match m.surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(frame) | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                        let screen = frame.texture.create_view(&Default::default());
                        // a paused wallpaper is drawn once more, into its picture, and then left alone
                        if !paused[i] || fresh {
                            if let Some(source) = m.painter.paint(&gpu, m.picture.as_ref().map_or(&screen, |p| &p.0), &look) {
                                over = Some(source);
                            }
                        }
                        if corners {
                            overlay.set_hue(i, m.painter.hue());
                            overlay.paint(&gpu, &screen, i, view, m.picture.as_ref().map(|p| &p.1));
                        }
                        queue.present(frame);
                    }
                    wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => m.surface.configure(&device, &m.config),
                    _ => {} // not showing: skip the frame
                }
            }
            // the cursor resting on a waiting app marks it seen
            match (over, &resting) {
                (Some(source), Some((old, since))) if source == *old => {
                    if since.elapsed() >= REST {
                        on_seen(&source);
                        resting = None;
                    }
                }
                (Some(source), _) => resting = Some((source, Instant::now())),
                (None, _) => resting = None,
            }

            busy += began.elapsed();
            frames += 1;
            if options.stats && report.elapsed() >= Duration::from_secs(5) {
                let (private, in_ram) = memory_mb();
                println!("{:.1} s: {:.2} ms a frame, {private:.0} MB private, {in_ram:.0} MB in RAM", start.elapsed().as_secs_f32(), busy.as_secs_f64() * 1000.0 / frames as f64);
                (report, frames, busy) = (Instant::now(), 0, Duration::ZERO);
            }
            next += step;
            let after = Instant::now();
            if next > after {
                std::thread::sleep(next - after);
            } else {
                next = after;
            }
        }
        // surfaces go before their windows
        let hwnds: Vec<HWND> = monitors.iter().map(|m| m.hwnd).collect();
        drop(monitors);
        for hwnd in hwnds {
            let _ = DestroyWindow(hwnd);
        }
    }
    Ok(())
}

/// The cursor inside an ordinary window, px from its top-left
fn cursor_in(hwnd: HWND) -> Option<(f32, f32)> {
    unsafe {
        let mut p = POINT::default();
        GetCursorPos(&mut p).ok()?;
        let _ = ScreenToClient(hwnd, &mut p);
        let mut rect = Default::default();
        GetClientRect(hwnd, &mut rect).ok()?;
        (p.x >= 0 && p.y >= 0 && p.x < rect.right && p.y < rect.bottom).then_some((p.x as f32, p.y as f32))
    }
}

/// Every monitor's rectangle on the virtual screen (for the test program; the app has its own list)
pub fn monitors() -> Vec<Rect> {
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
    unsafe extern "system" fn each(_: HMONITOR, _: HDC, r: *mut windows::Win32::Foundation::RECT, out: LPARAM) -> BOOL {
        unsafe {
            let r = *r;
            (*(out.0 as *mut Vec<Rect>)).push(Rect { x: r.left, y: r.top, w: (r.right - r.left) as u32, h: (r.bottom - r.top) as u32, scale: 1.0 });
        }
        true.into()
    }
    let mut found: Vec<Rect> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut found as *mut Vec<Rect> as isize));
    }
    found
}
