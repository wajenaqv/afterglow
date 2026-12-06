//! What one wallpaper's frames cost the CPU on the graphics card's path
//! (working out the frame and handing it over, not the card's own time),
//! headless, and a fingerprint of a few frames to show a speed-up left the
//! picture the same (WS7-6).
//!
//!   cargo run --release --bin framecost -- <scene> [w h] [frames] [--opt k=v ...]
//!   (default 1920 x 1080, 600 frames at 20 fps of scene time)

#[cfg(any(windows, target_os = "macos"))]
fn main() {
    use afterglow_native::apps::{Apps, Reaction};
    use afterglow_native::headless::Headless;
    use afterglow_native::scenes::{self, Look, Opts};
    use afterglow_native::wall::cpu_seconds;
    use std::hash::{Hash, Hasher};
    use std::time::Instant;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let name = args.first().cloned().unwrap_or_else(|| "sakura".into());
    let plain: Vec<&String> = args.iter().skip(1).take_while(|a| !a.starts_with("--")).collect();
    let num = |i: usize, d: u32| plain.get(i).and_then(|v| v.parse().ok()).unwrap_or(d);
    let (w, h, frames) = (num(0, 1920), num(1, 1080), num(2, 600));
    let opts: Opts = args.windows(2).filter(|p| p[0] == "--opt").filter_map(|p| p[1].split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();

    let scene = scenes::by_name(&name).unwrap_or_else(|| panic!("no wallpaper {name}"));
    let g = Headless::new().unwrap_or_else(|e| panic!("{e}"));
    let to = scenes::Target { format: afterglow_native::headless::FORMAT, px_w: w, px_h: h, dpr: 1.0 };
    let mut painter = (scene.make)(&g.gpu(), to, &opts);
    let picture = g.picture(w, h);
    // two waiting apps and a message along the way, so reactions are costed too
    let mut apps = Apps::default();
    apps.on(Reaction::Lanterns(vec![("gmail".into(), [230, 80, 80]), ("slack".into(), [90, 200, 120])]), 0.0);

    let mut print = std::collections::hash_map::DefaultHasher::new();
    let (c0, t0) = (cpu_seconds(), Instant::now());
    let mut paint_cpu = 0.0;
    for f in 0..frames {
        let now = f as f64 / 20.0;
        if f == 100 {
            apps.on(Reaction::Pulse { source: "gmail".into(), colour: [230, 80, 80], afterglow: 6.0 }, now);
        }
        apps.tidy(now);
        let p0 = cpu_seconds();
        painter.paint(&g.gpu(), &picture.view, &Look { t: now + 20.0, now, apps: &apps, cursor: None });
        paint_cpu += cpu_seconds() - p0;
        if f % 150 == 149 {
            g.read(&picture).hash(&mut print);
        } else if f % 20 == 19 {
            g.settle();
        }
    }
    let took = t0.elapsed().as_secs_f64();
    let cpu = cpu_seconds() - c0;
    println!(
        "{name} {w}x{h}, {frames} frames: {:.2} ms CPU a frame in paint ({:.2} with the rest), {:.1}% of a core at 20 fps; picture {:016x}",
        paint_cpu * 1000.0 / frames as f64,
        cpu * 1000.0 / frames as f64,
        paint_cpu / frames as f64 * 20.0 * 100.0,
        print.finish()
    );
    let _ = took;
}

#[cfg(not(any(windows, target_os = "macos")))]
fn main() {
    eprintln!("framecost runs on Windows and macOS only");
}
