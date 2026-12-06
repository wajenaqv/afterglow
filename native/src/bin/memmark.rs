//! The memory high-water mark (WS7-5): after the black hole has shown, does
//! every wallpaper stay at its memory? Draws as the walls do on a wallpaper
//! switch (wall.rs Msg::Scene: a new painter on the same device), off screen,
//! and prints private memory and the graphics allocator's numbers after each:
//!
//!   1  satin
//!   2  the black hole
//!   3  satin again, same device       (the high-water mark, if any)
//!   4  satin on a fresh device        (what making the device again gives back)
//!
//!   cargo run --release --bin memmark -- [w h] [frames]
//!   (default 3840 x 2160, 120 frames each)

#[cfg(any(windows, target_os = "macos"))]
fn main() {
    use afterglow_native::apps::Apps;
    use afterglow_native::scenes::{self, Look, Opts, Target};
    use afterglow_native::wall::{device, instance, memory_mb};

    let args: Vec<String> = std::env::args().skip(1).collect();
    let num = |i: usize, d: u32| args.get(i).and_then(|v| v.parse().ok()).unwrap_or(d);
    let (w, h, frames) = (num(0, 3840), num(1, 2160), num(2, 120));
    let format = wgpu::TextureFormat::Bgra8Unorm;
    let apps = Apps::default();

    // one wallpaper drawn `frames` times into a picture the size of a screen, then dropped
    let draw = |dev: &wgpu::Device, queue: &wgpu::Queue, name: &str| {
        let scene = scenes::by_name(name).unwrap();
        let gpu = afterglow_native::gpu::Gpu { device: dev, queue };
        let to = Target { format, px_w: w, px_h: h, dpr: 1.0 };
        let mut painter = (scene.make)(&gpu, to, &Opts::new());
        let picture = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("memmark"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = picture.create_view(&Default::default());
        for f in 0..frames {
            let t = 20.0 + f as f64 / 20.0;
            painter.paint(&gpu, &view, &Look { t, now: t - 20.0, apps: &apps, cursor: None });
            if f % 20 == 19 {
                let _ = dev.poll(wgpu::PollType::wait_indefinitely());
            }
        }
        let _ = dev.poll(wgpu::PollType::wait_indefinitely());
    };
    let report = |label: &str, dev: &wgpu::Device| {
        let _ = dev.poll(wgpu::PollType::wait_indefinitely());
        let (private, ram) = memory_mb();
        let gpu = dev.generate_allocator_report().map_or("no allocator report".into(), |r| {
            format!("graphics: {:.0} MB in use, {:.0} MB reserved in {} blocks", r.total_allocated_bytes as f64 / 1048576.0, r.total_reserved_bytes as f64 / 1048576.0, r.blocks.len())
        });
        println!("{label:<34} private {private:6.0} MB  RAM {ram:6.0} MB  {gpu}");
    };

    println!("memmark: {w}x{h}, {frames} frames each");
    let inst = instance();
    let (adapter, dev, queue) = device(&inst, None).unwrap_or_else(|e| panic!("{e}"));
    println!("on {}", adapter.get_info().name);
    report("0 device made", &dev);
    draw(&dev, &queue, "satin");
    report("1 satin", &dev);
    draw(&dev, &queue, "blackhole");
    report("2 black hole (dropped)", &dev);
    draw(&dev, &queue, "satin");
    report("3 satin again, same device", &dev);
    drop((dev, queue, adapter));
    let (_, dev, queue) = device(&inst, None).unwrap_or_else(|e| panic!("{e}"));
    report("  fresh device", &dev);
    draw(&dev, &queue, "satin");
    report("4 satin on a fresh device", &dev);
}

#[cfg(not(any(windows, target_os = "macos")))]
fn main() {
    eprintln!("memmark runs on Windows and macOS only");
}
