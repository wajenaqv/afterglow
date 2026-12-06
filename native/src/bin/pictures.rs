//! Picture tests (WS10-4): every still in test-references/manifest.json drawn
//! by the native renderer, headless, at the same moment and size, and compared
//! with the 0.1.24 web version's measurements:
//!
//!   light  the total light within 3% (native / reference between 0.97 and 1.03)
//!   grid   the mean difference over the 32 x 18 boxes under 5% (as
//!          tools/references.js `compare`: sum |a - b| / sum max(a, b))
//!
//! A failure gets a side-by-side picture (reference, native, difference) in
//! the report, native/target/pictures/index.html.
//!
//!   bun run test:pictures                  every still
//!   ... -- --only satin                    those whose name has "satin" in it
//!   ... -- --full <dir>                    the full-size reference PNGs (test-references/full,
//!                                          git-ignored; also AFTERGLOW_REFS_FULL): pixel
//!                                          differences in the report, not only boxes
//!   ... -- --renderer gpu|cpu              which native renderer draws (cpu: every still, each also
//!                                          compared with the GPU picture when there is a card)
//!   ... -- --out <dir>                     where the report goes
//!   ... -- --keep                          write every native picture, not only failures'
//!
//! Exit code 1 when any still fails.

use afterglow_native::apps::Apps;
use afterglow_native::headless::{self, Headless, Measure};
use afterglow_native::scenes::{self, Opts, clocktime};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Instant;

const LIGHT_WITHIN: f64 = 0.03;
const GRID_UNDER: f64 = 0.05;

/// What the reference itself is known to get wrong or leave out (test-references/README.md)
fn known_gap(wallpaper: &str, render: &str) -> Option<&'static str> {
    match (wallpaper, render) {
        ("startrails", "gpu") => Some("reference drawn by the web's canvas (star trails has one renderer)"),
        ("blackhole", "gpu") => Some("reference drawn by the web's canvas (its still mode uses the canvas version)"),
        _ => None,
    }
}

/// What the web's still mode fixes that native leaves to chance, passed as the
/// wallpaper's own options (a test-only path: the scenes are unchanged)
fn still_hooks(wallpaper: &str, opts: &mut Opts, at: f64) {
    // jellyfish.js: a still's big jelly wears hue floor(at * 7.3) (native: random each start)
    if wallpaper == "big-jellyfish" && !opts.contains_key("hue") {
        opts.insert("hue".into(), ((at * 7.3).floor() as i64 % 6 + 1).to_string());
    }
}

/// The native renderers: the graphics card, or the CPU renderer (WS1; its
/// pictures are compared with the card's too, when there is one)
#[derive(Clone, Copy, PartialEq)]
enum Renderer {
    Gpu,
    Cpu,
}

struct Row {
    name: String,
    wallpaper: String,
    variant: String,
    size: (u32, u32),
    render: String,
    ratio: f64,
    diff: f64,
    ok: bool,
    note: String,
    ms: f64,
    picture: Option<String>,
    /// a CPU run: (light ratio, grid difference) against the native GPU's picture
    vs_gpu: Option<(f64, f64)>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest_path = after("--manifest").map(PathBuf::from).unwrap_or_else(|| here.join("../test-references/manifest.json"));
    let full = after("--full").or_else(|| std::env::var("AFTERGLOW_REFS_FULL").ok()).map(PathBuf::from).or_else(|| Some(here.join("../test-references/full"))).filter(|p| p.is_dir());
    let out = after("--out").map(PathBuf::from).unwrap_or_else(|| here.join("target/pictures"));
    let only = after("--only");
    let keep = args.iter().any(|a| a == "--keep");
    let renderer = match after("--renderer").as_deref() {
        None | Some("gpu") => Renderer::Gpu,
        Some("cpu") => Renderer::Cpu,
        Some(other) => fail(&format!("no renderer called {other}: gpu or cpu")),
    };

    let manifest: Value = serde_json::from_str(&std::fs::read_to_string(&manifest_path).unwrap_or_else(|e| fail(&format!("{}: {e}", manifest_path.display())))).unwrap_or_else(|e| fail(&format!("manifest: {e}")));
    let items = manifest["items"].as_array().cloned().unwrap_or_default();
    std::fs::create_dir_all(&out).unwrap_or_else(|e| fail(&format!("{}: {e}", out.display())));
    // the graphics card: what draws (gpu), or what the CPU's pictures are also compared with (cpu)
    let gpu = match (Headless::new(), renderer) {
        (Ok(g), _) => Some(g),
        (Err(e), Renderer::Gpu) => fail(&e),
        (Err(e), Renderer::Cpu) => {
            println!("no graphics card ({e}): the CPU's pictures are compared with the references only");
            None
        }
    };
    let card = gpu.as_ref().map_or("no graphics card".to_string(), |g| format!("{}{}", g.name, if g.software { " (software)" } else { "" }));
    let drawn_on = match renderer {
        Renderer::Gpu => card.clone(),
        Renderer::Cpu => format!("the CPU ({} threads), compared with {card} too", afterglow_native::cpu::threads()),
    };
    println!("picture tests: {} stills, drawn on {drawn_on}", items.len());
    println!("full-size references: {}", full.as_ref().map_or("not found (boxes only; pass --full <dir>)".into(), |p| p.display().to_string()));

    // the moment every reference shows as now (test-only: the app never freezes the clock)
    clocktime::freeze(Some(clocktime::reference_moment()));
    let apps = Apps::default();
    let mut rows = Vec::new();
    let mut skipped = 0;
    for item in &items {
        let name = item["name"].as_str().unwrap_or_default().to_string();
        if only.as_ref().is_some_and(|o| !name.contains(o.as_str())) {
            continue;
        }
        let wallpaper = item["wallpaper"].as_str().unwrap_or_default().to_string();
        let render = item["render"].as_str().unwrap_or("gpu").to_string();
        // a GPU run skips the web's canvas stills; the CPU renderer is held to
        // every still (it draws the same pictures as the native GPU renderer)
        if render == "cpu" && renderer == Renderer::Gpu {
            skipped += 1;
            continue;
        }
        let size = (item["size"][0].as_u64().unwrap_or(1920) as u32, item["size"][1].as_u64().unwrap_or(1080) as u32);
        let at = item["at"].as_f64().unwrap_or(40.0);
        let mut opts: Opts = item["options"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().map_or_else(|| v.to_string(), str::to_string))).collect()).unwrap_or_default();
        still_hooks(&wallpaper, &mut opts, at);
        let mut row = Row { name: name.clone(), wallpaper: wallpaper.clone(), variant: item["variant"].as_str().unwrap_or_default().into(), size, render: render.clone(), ratio: 0.0, diff: 1.0, ok: false, note: String::new(), ms: 0.0, picture: None, vs_gpu: None };
        let Some(scene) = scenes::by_name(&wallpaper) else {
            row.note = "no native wallpaper by this name".into();
            println!("  FAIL {name}: {}", row.note);
            rows.push(row);
            continue;
        };
        let reference = Measure { light: item["light"].as_f64().unwrap_or(0.0), gw: item["grid"]["w"].as_u64().unwrap_or(32) as usize, gh: item["grid"]["h"].as_u64().unwrap_or(18) as usize, rgb: item["grid"]["rgb"].as_array().map(|a| a.iter().map(|v| v.as_f64().unwrap_or(0.0)).collect()).unwrap_or_default() };

        let began = Instant::now();
        let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match (renderer, &gpu) {
            (Renderer::Gpu, Some(gpu)) => Some(headless::still(gpu, scene, &opts, size.0, size.1, 1.0, at, &apps, 10.0)),
            (Renderer::Gpu, None) => None,
            (Renderer::Cpu, _) => headless::still_cpu(scene, &opts, size.0, size.1, 1.0, at, &apps, 10.0),
        }));
        row.ms = began.elapsed().as_secs_f64() * 1000.0;
        let pixels = match drawn {
            Ok(Some(p)) => p,
            Ok(None) => {
                row.note = "no CPU version for these options".into();
                println!("  FAIL {name}: {}", row.note);
                rows.push(row);
                continue;
            }
            Err(_) => {
                row.note = "the wallpaper panicked while drawing".into();
                println!("  FAIL {name}: {}", row.note);
                rows.push(row);
                continue;
            }
        };
        let native = headless::measure(&pixels, size.0, size.1);
        (row.ratio, row.diff) = compare(&native, &reference);
        row.ok = (row.ratio - 1.0).abs() <= LIGHT_WITHIN && row.diff < GRID_UNDER;
        if let Some(gap) = known_gap(&wallpaper, &render) {
            row.note = gap.into();
        }
        // the CPU's picture against the card's picture of the same still (told, not
        // part of the pass mark: the reference is what counts)
        if renderer == Renderer::Cpu
            && let Some(gpu) = &gpu
            && let Ok(card) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| headless::still(gpu, scene, &opts, size.0, size.1, 1.0, at, &apps, 10.0)))
        {
            let (ratio, diff) = compare(&native, &headless::measure(&card, size.0, size.1));
            row.vs_gpu = Some((ratio, diff));
            if (ratio - 1.0).abs() > LIGHT_WITHIN || diff >= GRID_UNDER {
                row.note = [row.note.as_str(), &format!("differs from the native GPU: light x{ratio:.3}, grid {:.1}%", diff * 100.0)].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("; ");
            }
        }
        if !row.ok || keep {
            let file = format!("{name}.png");
            let side = side_by_side(&pixels, size, &native, &reference, full.as_deref().map(|d| d.join(format!("{name}.png"))).as_deref());
            if let Err(e) = headless::save_png(&out.join(&file), side.0, side.1, &side.2) {
                eprintln!("  {e}");
            }
            row.picture = Some(file);
        }
        println!("  {} {name}: light x{:.3}, grid {:.1}%{}", if row.ok { "ok  " } else { "FAIL" }, row.ratio, row.diff * 100.0, if row.note.is_empty() { String::new() } else { format!(" ({})", row.note) });
        rows.push(row);
    }

    let failed = rows.iter().filter(|r| !r.ok).count();
    write_report(&out, &rows, &drawn_on, full.is_some());
    println!("\n{} of {} stills pass ({skipped} skipped: drawn by the web's canvas renderer, which a GPU run leaves out); report: {}", rows.len() - failed, rows.len(), out.join("index.html").display());
    if failed > 0 {
        std::process::exit(1);
    }
}

/// (native light / reference light, grid difference): tools/references.js `compare`
fn compare(a: &Measure, b: &Measure) -> (f64, f64) {
    let ratio = if b.light > 0.0 { a.light / b.light } else if a.light > 0.0 { f64::INFINITY } else { 1.0 };
    if a.rgb.len() != b.rgb.len() {
        return (ratio, 1.0);
    }
    let (mut d, mut m) = (0.0, 0.0);
    for (x, y) in a.rgb.iter().zip(&b.rgb) {
        // the references are rounded to 0.1
        let x = (x * 10.0).round() / 10.0;
        d += (x - y).abs();
        m += x.max(*y);
    }
    (ratio, if m > 0.0 { d / m } else { 0.0 })
}

/// One picture for a failure, each panel 640 px wide: top the reference (full
/// size if there is one), the native picture and their difference; below, the
/// same three as 32 x 18 boxes (always there: the manifest has them)
fn side_by_side(native: &[u8], (w, h): (u32, u32), nm: &Measure, rm: &Measure, full: Option<&Path>) -> (u32, u32, Vec<u8>) {
    let pw = 640u32;
    let ph = (pw as f64 * h as f64 / w as f64).round() as u32;
    let reference = full.and_then(|p| headless::load_png(p).ok()).filter(|r| (r.0, r.1) == (w, h)).map(|r| r.2);
    let shrink = |px: &[u8]| -> Vec<u8> {
        let mut o = vec![0u8; (pw * ph * 4) as usize];
        for y in 0..ph {
            for x in 0..pw {
                let (sx, sy) = ((x * w / pw) as usize, (y * h / ph) as usize);
                let (ex, ey) = ((((x + 1) * w / pw) as usize).max(sx + 1), (((y + 1) * h / ph) as usize).max(sy + 1));
                let mut acc = [0u32; 3];
                for yy in sy..ey {
                    for xx in sx..ex {
                        let i = (yy * w as usize + xx) * 4;
                        for c in 0..3 {
                            acc[c] += px[i + c] as u32;
                        }
                    }
                }
                let n = ((ex - sx) * (ey - sy)) as u32;
                let o_i = ((y * pw + x) * 4) as usize;
                for c in 0..3 {
                    o[o_i + c] = (acc[c] / n) as u8;
                }
                o[o_i + 3] = 255;
            }
        }
        o
    };
    let diff = |a: &[u8], b: &[u8]| -> Vec<u8> { a.chunks(4).zip(b.chunks(4)).flat_map(|(p, q)| [0, 1, 2].map(|c| ((p[c] as i32 - q[c] as i32).unsigned_abs() * 3).min(255) as u8).into_iter().chain([255])).collect() };
    let boxes = |m: &Measure| -> Vec<u8> {
        let mut o = vec![0u8; (pw * ph * 4) as usize];
        for y in 0..ph {
            for x in 0..pw {
                let k = (y as usize * m.gh / ph as usize) * m.gw + x as usize * m.gw / pw as usize;
                let i = ((y * pw + x) * 4) as usize;
                for c in 0..3 {
                    o[i + c] = m.rgb.get(k * 3 + c).copied().unwrap_or(0.0).round().clamp(0.0, 255.0) as u8;
                }
                o[i + 3] = 255;
            }
        }
        o
    };
    let n_small = shrink(native);
    let blank = vec![0u8; (pw * ph * 4) as usize];
    let (r_small, d_small) = match &reference {
        Some(r) => {
            let r_small = shrink(r);
            let d = shrink(&diff(native, r));
            (r_small, d)
        }
        None => (blank.clone(), blank),
    };
    let (rb, nb) = (boxes(rm), boxes(nm));
    let db = diff(&nb, &rb);
    let panels = [r_small, n_small, d_small, rb, nb, db];
    let (ow, oh) = (pw * 3 + 8, ph * 2 + 4);
    let mut o = vec![40u8; (ow * oh * 4) as usize];
    for (k, p) in panels.iter().enumerate() {
        let (ox, oy) = ((k as u32 % 3) * (pw + 4), (k as u32 / 3) * (ph + 4));
        for y in 0..ph {
            let src = &p[(y * pw * 4) as usize..((y + 1) * pw * 4) as usize];
            let at = (((oy + y) * ow + ox) * 4) as usize;
            o[at..at + src.len()].copy_from_slice(src);
        }
    }
    (ow, oh, o)
}

fn write_report(out: &Path, rows: &[Row], card: &str, full: bool) {
    let mut html = String::from("<!doctype html><meta charset=utf-8><title>Picture tests</title><style>body{background:#0b0d0c;color:#cfe;font:14px ui-monospace,monospace;margin:16px}table{border-collapse:collapse}td,th{padding:3px 10px;border-bottom:1px solid #223;text-align:left}.bad{color:#ff7a6b}.ok{color:#5f9}img{max-width:100%;display:block;margin:6px 0 24px}</style>");
    let failed: Vec<&Row> = rows.iter().filter(|r| !r.ok).collect();
    html += &format!("<h1>Picture tests</h1><p>{} of {} stills pass &middot; drawn on {} &middot; light within {}%, grid under {}% &middot; {}</p>", rows.len() - failed.len(), rows.len(), esc(card), LIGHT_WITHIN * 100.0, GRID_UNDER * 100.0, if full { "full-size references" } else { "boxes only (no full-size references)" });
    html += "<p>Each failure: reference, native, difference (x3); below, the same as 32 x 18 boxes.</p><table><tr><th></th><th>still</th><th>light</th><th>grid</th><th>vs GPU</th><th>ms</th><th>note</th></tr>";
    for r in rows {
        html += &format!("<tr><td class={}>{}</td><td>{}</td><td>x{:.3}</td><td>{:.1}%</td><td>{}</td><td>{:.0}</td><td>{}</td></tr>", if r.ok { "ok" } else { "bad" }, if r.ok { "ok" } else { "FAIL" }, r.picture.as_ref().map_or(esc(&r.name), |p| format!("<a href='#{0}'>{1}</a>", esc(p), esc(&r.name))), r.ratio, r.diff * 100.0, r.vs_gpu.map_or(String::new(), |(l, g)| format!("x{l:.3}, {:.1}%", g * 100.0)), r.ms, esc(&r.note));
    }
    html += "</table>";
    for r in rows.iter().filter(|r| r.picture.is_some()) {
        let p = r.picture.as_ref().unwrap();
        html += &format!("<h3 id='{0}'>{1} &middot; light x{2:.3} &middot; grid {3:.1}%</h3><img src='{0}' loading=lazy>", esc(p), esc(&r.name), r.ratio, r.diff * 100.0);
    }
    let _ = std::fs::write(out.join("index.html"), html);
    let json: Vec<Value> = rows.iter().map(|r| serde_json::json!({ "name": r.name, "wallpaper": r.wallpaper, "variant": r.variant, "size": [r.size.0, r.size.1], "render": r.render, "light_ratio": r.ratio, "grid_diff": r.diff, "ok": r.ok, "note": r.note, "ms": r.ms, "vs_gpu": r.vs_gpu.map(|(l, g)| serde_json::json!({ "light_ratio": l, "grid_diff": g })) })).collect();
    let _ = std::fs::write(out.join("results.json"), serde_json::to_string_pretty(&json).unwrap_or_default());
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\'', "&#39;")
}

fn fail(why: &str) -> ! {
    eprintln!("pictures: {why}");
    std::process::exit(2)
}
