//! Picture sheets for judging wallpapers by eye (WS5-7), drawn natively off
//! screen: what tools/compare.html, clocks.html and clock-match.html did with
//! the web wallpapers. Each writes PNGs and an index.html to open.
//!
//!   bun run sheets compare [wall] [k=v ...]   GPU and CPU side by side with
//!                                             the difference, every wallpaper
//!                                             with a CPU version (or just `wall`)
//!   bun run sheets clocks [k=v ...]           every clock wallpaper style
//!   bun run sheets clock-match [k=v ...]      the hover clock over every wallpaper,
//!                                             in the colours it takes from it
//!                                             (style=doom colour=wallpaper tint=...)
//!
//!   --at <s>    the scene moment (default 40)
//!   --out <dir> where the sheet goes (default native/target/sheets/<sheet>)
//!
//! The clock reads the picture tests' reference moment, so sheets compare
//! from one run to the next.

use afterglow_native::offscreen::{self, Offscreen, cpu_can_draw};
use afterglow_native::scenes::{self, Opts, clockstyles, clocktime};
use serde_json::json;
use std::path::{Path, PathBuf};

const W: u32 = 960;
const H: u32 = 540;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let at: f64 = after("--at").and_then(|v| v.parse().ok()).unwrap_or(40.0);
    let flags: Vec<&String> = args.iter().enumerate().filter(|(i, a)| a.starts_with("--") || (*i > 0 && args[i - 1].starts_with("--"))).map(|(_, a)| a).collect();
    let words: Vec<&str> = args.iter().filter(|a| !flags.contains(a)).map(String::as_str).collect();
    let (sheet, rest) = words.split_first().unwrap_or_else(|| fail("which sheet: compare, clocks or clock-match"));
    let opts: Opts = rest.iter().filter_map(|w| w.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let wall = rest.iter().find(|w| !w.contains('=')).copied();
    let out = after("--out").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("target/sheets").join(sheet));
    std::fs::create_dir_all(&out).unwrap_or_else(|e| fail(&format!("{}: {e}", out.display())));
    clocktime::freeze(Some(clocktime::reference_moment()));
    let mut off = Offscreen::new();
    let tiles = match *sheet {
        "compare" => compare(&mut off, wall, &opts, at, &out),
        "clocks" => clocks(&mut off, &opts, at, &out),
        "clock-match" => clock_match(&mut off, &opts, at, &out),
        other => fail(&format!("no sheet called {other}: compare, clocks or clock-match")),
    };
    let page = out.join("index.html");
    std::fs::write(&page, index(sheet, &tiles)).unwrap_or_else(|e| fail(&e.to_string()));
    println!("{} pictures: {}", tiles.len(), page.display());
}

/// One picture of a sheet: its file and caption
struct Tile {
    file: String,
    caption: String,
}

fn save(out: &Path, file: &str, w: u32, h: u32, rgba: &[u8]) -> String {
    let png = offscreen::png(w, h, rgba).unwrap_or_else(|e| fail(&e));
    std::fs::write(out.join(file), png).unwrap_or_else(|e| fail(&e.to_string()));
    file.to_string()
}

fn with(opts: &Opts, more: &[(&str, &str)]) -> Opts {
    let mut o = opts.clone();
    o.extend(more.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    o
}

/// GPU and CPU stills of each wallpaper with a CPU version, and how far apart
/// they are (the picture tests' light ratio; the difference picture x4)
fn compare(off: &mut Offscreen, wall: Option<&str>, opts: &Opts, at: f64, out: &Path) -> Vec<Tile> {
    let mut tiles = Vec::new();
    for scene in scenes::ALL.iter().filter(|s| wall.is_none_or(|w| w == s.name)) {
        if !cpu_can_draw(scene.name, opts) {
            if wall.is_some() {
                fail(&format!("{} has no CPU version with these options", scene.name));
            }
            continue;
        }
        let shot = |off: &mut Offscreen, render: &str| off.still(scene.name, &with(opts, &[("render", render)]), W, H, 1.0, at).unwrap_or_else(|e| fail(&format!("{}: {e}", scene.name)));
        let gpu = shot(off, "gpu");
        let cpu = shot(off, "cpu");
        let light = |px: &[u8]| px.chunks_exact(4).map(|p| p[0] as f64 + p[1] as f64 + p[2] as f64).sum::<f64>();
        let ratio = light(&cpu.rgba) / light(&gpu.rgba).max(1.0);
        let diff: Vec<u8> = gpu.rgba.chunks_exact(4).zip(cpu.rgba.chunks_exact(4)).flat_map(|(a, b)| {
            let d = |i: usize| (a[i].abs_diff(b[i]) as u16 * 4).min(255) as u8;
            [d(0), d(1), d(2), 255]
        }).collect();
        println!("{:<20} light cpu/gpu {ratio:.3}", scene.name);
        let n = scene.name;
        tiles.push(Tile { file: save(out, &format!("{n}-gpu.png"), W, H, &gpu.rgba), caption: format!("{n} · GPU") });
        tiles.push(Tile { file: save(out, &format!("{n}-cpu.png"), W, H, &cpu.rgba), caption: format!("{n} · CPU · light {ratio:.3}") });
        tiles.push(Tile { file: save(out, &format!("{n}-diff.png"), W, H, &diff), caption: format!("{n} · difference x4") });
    }
    tiles
}

/// Every clock wallpaper style, the switched-off ones too
fn clocks(off: &mut Offscreen, opts: &Opts, at: f64, out: &Path) -> Vec<Tile> {
    let more = ["tube", "jelly", "eclipse", "radar", "scope"];
    let styles: Vec<&str> = clockstyles::STYLES.iter().copied().chain(more).collect();
    styles.iter().enumerate().map(|(i, style)| {
        let shot = off.still("clock", &with(opts, &[("style", style)]), W, H, 1.0, at).unwrap_or_else(|e| fail(&format!("{style}: {e}")));
        Tile { file: save(out, &format!("clock-{style}.png"), W, H, &shot.rgba), caption: format!("{}. {style}", i + 1) }
    }).collect()
}

/// The hover clock over every wallpaper, in the colours it takes from it
fn clock_match(off: &mut Offscreen, opts: &Opts, at: f64, out: &Path) -> Vec<Tile> {
    let style = opts.get("style").map_or("doom", String::as_str).to_string();
    let colour = opts.get("colour").map_or("wallpaper", String::as_str).to_string();
    let wall_opts: Opts = opts.iter().filter(|(k, _)| *k != "style" && *k != "colour").map(|(k, v)| (k.clone(), v.clone())).collect();
    let mut tiles = Vec::new();
    for scene in scenes::ALL.iter().filter(|s| s.name != "clock") {
        let mut c = off.corners(scene.name, &wall_opts, W, H, Box::new(|a| Ok(a.to_string()))).unwrap_or_else(|e| fail(&format!("{}: {e}", scene.name)));
        c.event("clock", &json!({ "on": true, "always": true, "corner": "top-right", "style": style, "colour": colour }));
        let mut rgba = Vec::new();
        for _ in 0..25 {
            c.frame(off, at, None, false, &mut rgba); // the clock eases in
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        println!("{}", scene.name);
        tiles.push(Tile { file: save(out, &format!("{}.png", scene.name), W, H, &rgba), caption: scene.name.to_string() });
    }
    tiles
}

fn index(sheet: &str, tiles: &[Tile]) -> String {
    let cols = if sheet == "compare" { 3 } else { 4 };
    let figures: String = tiles.iter().map(|t| format!("<figure><img src=\"{}\"><figcaption>{}</figcaption></figure>\n", t.file, t.caption)).collect();
    format!(
        "<!doctype html><meta charset=\"utf-8\"><title>{sheet}</title>\n<style>body{{margin:0;padding:10px;background:#111;color:#9c9;font:13px/1.3 Consolas,monospace;display:grid;grid-template-columns:repeat({cols},1fr);gap:10px}}figure{{margin:0}}img{{width:100%;display:block;background:#000}}</style>\n{figures}"
    )
}

fn fail(why: &str) -> ! {
    eprintln!("sheets: {why}");
    std::process::exit(2)
}
