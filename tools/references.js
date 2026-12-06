// WS10-2: reference stills of every web wallpaper (see references.html).
// Each still is drawn by the wallpaper's own still mode (?still=…&at=…), with
// a frozen clock (__now) and a seeded Math.random (__seed) injected by the
// dev server, so the same checkout gives the same pictures.
import { WALLPAPERS } from "../src/wallpapers/catalog.js";

// The moment every still shows: 10:08 on 2026-12-05, local time
const NOW = new Date(2026, 11, 5, 10, 8, 0).getTime();
const SEED = 1;
const AT = [40, 137]; // seconds into the wallpaper: every still at 40, defaults also at 137
const LAND = [1920, 1080], PORT = [1080, 1920];
const GRID = [32, 18];
// options that only change hover behaviour: they don't show in a still
const HOVER_ONLY = new Set(["fx", "scramble"]);

const $ = (id) => document.getElementById(id);
const log = (text, cls = "") => {
  const line = document.createElement("div");
  if (cls) line.className = cls;
  line.textContent = text;
  $("log").append(line);
  $("log").scrollTop = $("log").scrollHeight;
};

// ---- the list of stills ----
// Every wallpaper at its defaults; then each option's other choices, one at a
// time, the rest left at their defaults (not every combination).
function variants(w) {
  const out = [{ key: "default", opts: {} }];
  for (const o of w.options || []) {
    if (HOVER_ONLY.has(o.key) || o.type === "color" || !o.choices) continue;
    for (const [value] of o.choices) {
      if (!value) continue;
      const opts = { [o.key]: value };
      // "my own colours" uses the colour options' defaults
      if (o.key === "tint" && value === "custom") for (const c of w.options) if (c.type === "color") opts[c.key] = c.value.replace("#", "");
      out.push({ key: `${o.key}=${value}`, opts });
    }
  }
  return out;
}

function jobs(defaultsOnly) {
  const only = $("only").value.trim();
  const list = [];
  for (const w of WALLPAPERS) {
    if (only && w.id !== only) continue;
    for (const v of variants(w)) {
      const isDefault = v.key === "default";
      if (defaultsOnly && !isDefault) continue;
      const add = (size, render, at) => list.push({ wall: w.id, variant: v.key, opts: v.opts, size, render, at });
      add(LAND, "gpu", AT[0]);
      if (isDefault) {
        add(LAND, "gpu", AT[1]);
        add(PORT, "gpu", AT[0]);
        add(LAND, "cpu", AT[0]);
      }
    }
  }
  return list;
}

const fileName = (j) =>
  j.live
    ? `${j.wall}__${j.variant.replace(/[^a-z0-9=.-]/gi, "-").toLowerCase()}__${j.size[0]}x${j.size[1]}__dpr${j.dpr}__live__e${j.elapsed}`
    : `${j.wall}__${j.variant.replace(/[^a-z0-9=.-]/gi, "-").toLowerCase()}__${j.size[0]}x${j.size[1]}__${j.render}__t${j.at}`;

// ---- live stills (WS10-12) ----
// What still mode can't show: a 2x screen (still mode draws at ratio 1), the
// black hole on its GPU renderer (its still mode uses the canvas one), and
// reactions. These run the wallpaper as the app does, on the dev server's
// virtual clock (?__virtual: frames and timers move only when told), at
// ?__dpr, with reactions posted in at set moments, and are captured after
// `elapsed` seconds of that clock (after the fade-in at start: 3 s or more).
// size is in CSS px; the picture is size x dpr. Reactions arrive at 4 s.
// The scene time is elapsed plus the wallpaper's own start (40 s for most:
// a live frame at elapsed 0 is the still at 40).
const GREEN = [37, 211, 102], RED = [234, 67, 53];
const REACTIONS = {
  none: { elapsed: 7, script: [] }, // the same moment with nothing: what the others add to
  message: { elapsed: 5, script: [[4, { type: "pulse", colour: GREEN, afterglow: 4, source: "whatsapp" }]] },
  waiting: { elapsed: 7, script: [[4, { type: "lanterns", items: [{ source: "gmail", colour: RED }] }]] },
  flash: { elapsed: 4.1, script: [[4, { type: "flash" }]] },
  count: { elapsed: 11, script: [[4, { type: "count", n: 30 }]] },
};
const REACTION_WALLS = ["jellyfish", "big-jellyfish", "satin", "radar", "sakura", "clock", "silicon", "blackhole"];
function liveJobs() {
  const only = $("only").value.trim();
  const list = [];
  const add = (wall, variant, opts, dpr, elapsed, script = []) => {
    if (!only || only === wall) list.push({ live: true, wall, variant, opts, size: LAND, dpr, elapsed, script, render: "gpu" });
  };
  for (const w of WALLPAPERS) add(w.id, "default", {}, 2, 3); // a 2x screen
  const bh = WALLPAPERS.find((w) => w.id === "blackhole");
  for (const v of bh ? variants(bh) : []) add("blackhole", v.key, v.opts, 1, 3); // its GPU renderer
  for (const wall of REACTION_WALLS) {
    for (const [name, r] of Object.entries(REACTIONS)) {
      if (name === "count" && !wall.includes("jellyfish")) continue; // only the jellies count
      add(wall, name, {}, 1, r.elapsed, r.script);
    }
  }
  return list;
}

// One live still: the page at `size` CSS px with
// devicePixelRatio `dpr`, its virtual clock run to `elapsed`, reactions posted
// on the way; every canvas in the page laid into one picture, size x dpr px
function liveStill(j) {
  return new Promise((resolve, reject) => {
    const q = new URLSearchParams({ ...j.opts, hover: "0", __virtual: "1", __dpr: String(j.dpr), __now: String(NOW), __seed: String(SEED) });
    const frame = document.createElement("iframe");
    frame.width = j.size[0];
    frame.height = j.size[1];
    const timer = setTimeout(() => { frame.remove(); reject(new Error("timed out")); }, 120000);
    frame.onload = async () => {
      try {
        const win = frame.contentWindow, doc = frame.contentDocument;
        // fonts, shaders and images load on real time: give them a moment (the virtual clock stands still)
        await doc.fonts.ready;
        await new Promise((r) => setTimeout(r, 1500));
        const clock = win.__vclock;
        if (!clock) throw new Error("no virtual clock (open the tool on the dev server)");
        const script = [...j.script].sort((a, b) => a[0] - b[0]);
        let at = 0;
        for (const [when, reaction] of script) {
          clock.advance((when - at) * 1000);
          at = when;
          win.postMessage({ type: "reaction", reaction }, location.origin);
          await new Promise((r) => setTimeout(r, 50)); // the message is delivered
        }
        clock.advance((j.elapsed - at) * 1000);
        // the frame just drawn, before the browser shows it (WebGL keeps no copy after that)
        const out = document.createElement("canvas");
        out.width = j.size[0] * j.dpr;
        out.height = j.size[1] * j.dpr;
        const ctx = out.getContext("2d");
        ctx.fillStyle = win.getComputedStyle(doc.body).backgroundColor || "#000";
        ctx.fillRect(0, 0, out.width, out.height);
        for (const c of doc.querySelectorAll("canvas")) {
          const r = c.getBoundingClientRect();
          if (r.width && r.height && win.getComputedStyle(c).visibility !== "hidden") ctx.drawImage(c, r.left * j.dpr, r.top * j.dpr, r.width * j.dpr, r.height * j.dpr);
        }
        const renderer = doc.documentElement?.dataset?.renderer || "";
        out.toBlob((blob) => {
          clearTimeout(timer);
          frame.remove();
          blob ? resolve({ blob, renderer }) : reject(new Error("no picture"));
        }, "image/png");
      } catch (e) {
        clearTimeout(timer);
        frame.remove();
        reject(e);
      }
    };
    frame.src = `/wallpapers/${j.wall}.html?${q}`;
    $("stage").append(frame);
  });
}

// ---- drawing one still ----
function still(j) {
  return new Promise((resolve, reject) => {
    const id = "ref" + Math.random().toString(36).slice(2);
    const q = new URLSearchParams({ ...j.opts, still: id, at: String(j.at), render: j.render, hover: "0", __now: String(NOW), __seed: String(SEED) });
    const frame = document.createElement("iframe");
    frame.width = j.size[0];
    frame.height = j.size[1];
    const timer = setTimeout(() => { done(); reject(new Error("timed out")); }, 60000);
    const done = () => { clearTimeout(timer); removeEventListener("message", onMsg); frame.remove(); };
    const onMsg = (e) => {
      if (e.source !== frame.contentWindow || !e.data || e.data.still !== id) return;
      const renderer = frame.contentDocument?.documentElement?.dataset?.renderer || "";
      done();
      if (!(e.data.blob instanceof Blob)) return reject(new Error("no picture"));
      resolve({ blob: e.data.blob, renderer });
    };
    addEventListener("message", onMsg);
    frame.src = `/wallpapers/${j.wall}.html?${q}`;
    $("stage").append(frame);
  });
}

// ---- measuring ----
// light: mean of (r + g + b) / 3 over every pixel, 0-255. grid: the mean
// r, g, b of each of 32 x 18 boxes (18 x 32 on a portrait still), rounded.
async function measure(blob, w, h) {
  const bmp = await createImageBitmap(blob);
  const c = new OffscreenCanvas(bmp.width, bmp.height);
  const ctx = c.getContext("2d", { willReadFrequently: true });
  ctx.drawImage(bmp, 0, 0);
  const { data } = ctx.getImageData(0, 0, bmp.width, bmp.height);
  const [gx, gy] = bmp.width >= bmp.height ? GRID : [GRID[1], GRID[0]];
  const sums = new Float64Array(gx * gy * 3), counts = new Float64Array(gx * gy);
  let total = 0;
  for (let y = 0; y < bmp.height; y++) {
    const cy = Math.min(gy - 1, Math.floor((y * gy) / bmp.height));
    for (let x = 0; x < bmp.width; x++) {
      const i = (y * bmp.width + x) * 4, cx = Math.min(gx - 1, Math.floor((x * gx) / bmp.width)), k = cy * gx + cx;
      sums[k * 3] += data[i]; sums[k * 3 + 1] += data[i + 1]; sums[k * 3 + 2] += data[i + 2]; counts[k]++;
      total += data[i] + data[i + 1] + data[i + 2];
    }
  }
  const grid = Array.from(sums, (s, i) => Math.round((s / counts[Math.floor(i / 3)]) * 10) / 10);
  // a 480 px copy for people to look at
  const sw = bmp.width >= bmp.height ? 480 : Math.round((480 * bmp.width) / bmp.height);
  const sh = Math.round((sw * bmp.height) / bmp.width);
  const sc = new OffscreenCanvas(sw, sh);
  const sctx = sc.getContext("2d");
  sctx.imageSmoothingQuality = "high";
  sctx.drawImage(bmp, 0, 0, sw, sh);
  const small = await sc.convertToBlob({ type: "image/webp", quality: 0.85 });
  return { light: Math.round((total / (bmp.width * bmp.height * 3)) * 1000) / 1000, grid: { w: gx, h: gy, rgb: grid }, small, width: bmp.width, height: bmp.height };
}

// how far two measurements are apart: light ratio, and the mean difference
// over the grid boxes as a share of the brighter one's mean (0 = the same)
function compare(a, b) {
  const ratio = b.light ? a.light / b.light : a.light ? Infinity : 1;
  let d = 0, m = 0;
  for (let i = 0; i < a.grid.rgb.length; i++) { d += Math.abs(a.grid.rgb[i] - b.grid.rgb[i]); m += Math.max(a.grid.rgb[i], b.grid.rgb[i]); }
  return { ratio, diff: m ? d / m : 0 };
}

const save = (dir, name, body) =>
  fetch(`/__save-reference?dir=${dir}&name=${encodeURIComponent(name)}`, { method: "POST", body }).then((r) => { if (!r.ok) throw new Error(`save ${name}: ${r.status}`); });

// ---- runs ----
let busy = false;
async function run(defaultsOnly, live = false) {
  if (busy) return;
  busy = true;
  $("log").textContent = "";
  $("thumbs").textContent = "";
  const list = live ? liveJobs() : jobs(defaultsOnly);
  const info = await fetch("/__reference-info").then((r) => r.json()).catch(() => ({ commit: "unknown" }));
  const old = await fetch(`/test-references/${live ? "live.json" : "manifest.json"}`, { cache: "no-store" }).then((r) => (r.ok ? r.json() : null)).catch(() => null);
  // a partial run (defaults only, or one wallpaper) keeps the other entries
  const items = new Map((old?.items || []).map((it) => [it.name, it]));
  const gl = (() => {
    const g = document.createElement("canvas").getContext("webgl2");
    const ext = g && g.getExtension("WEBGL_debug_renderer_info");
    return ext ? g.getParameter(ext.UNMASKED_RENDERER_WEBGL) : g ? "webgl2" : "none";
  })();
  log(`${list.length} stills · commit ${info.commit.slice(0, 10)} · ${gl}`);
  let fails = 0;
  const t0 = performance.now();
  for (const [n, j] of list.entries()) {
    const name = fileName(j);
    $("status").textContent = `${n + 1} / ${list.length} · ${name}`;
    try {
      const { blob, renderer } = await (j.live ? liveStill(j) : still(j));
      const m = await measure(blob, ...j.size);
      await save("full", name + ".png", blob);
      await save("small", name + ".webp", m.small);
      items.set(name, j.live
        ? { name, wallpaper: j.wall, variant: j.variant, options: j.opts, size: j.size, live: true, dpr: j.dpr, elapsed: j.elapsed, script: j.script, renderer, light: m.light, grid: m.grid }
        : { name, wallpaper: j.wall, variant: j.variant, options: j.opts, size: j.size, render: j.render, renderer, at: j.at, light: m.light, grid: m.grid });
      const img = new Image();
      img.src = URL.createObjectURL(m.small);
      img.title = name;
      $("thumbs").append(img);
      const wrong = renderer && renderer !== j.render ? `  (asked ${j.render}, drew ${renderer})` : "";
      log(`${name}  light ${m.light}${wrong}`, wrong ? "bad" : "");
    } catch (e) {
      fails++;
      log(`${name}  FAILED: ${e.message}`, "bad");
    }
  }
  const manifest = {
    about: live ? "Live stills of the 0.1.24 web wallpapers (WS10-12): a 2x screen, the black hole on its GPU renderer, reactions. Drawn on the dev server's virtual clock to elapsed seconds (scene time = elapsed + the wallpaper's own start, 40 s for most), size in CSS px x dpr. Made by tools/references.html. light = mean of (r+g+b)/3 per pixel; grid = mean r,g,b per box, row by row." : "Reference stills of the 0.1.24 web wallpapers (WS10-2). Made by tools/references.html on the dev server. light = mean of (r+g+b)/3 per pixel; grid = mean r,g,b per box, row by row.",
    captured: new Date().toISOString(),
    commit: info.commit,
    clock: new Date(NOW).toString(),
    seed: SEED,
    browser: navigator.userAgent,
    gpu: gl,
    items: [...items.values()].sort((a, b) => a.name.localeCompare(b.name)),
  };
  // one line per still, so the file stays small and diffs stay readable
  const head = JSON.stringify({ ...manifest, items: undefined }, null, 1).replace(/\n}$/, "");
  const text = head + `,\n "items": [\n${manifest.items.map((it) => "  " + JSON.stringify(it)).join(",\n")}\n ]\n}
`;
  await save("root", live ? "live.json" : "manifest.json", new Blob([text], { type: "application/json" }));
  $("status").textContent = `done: ${list.length - fails} saved, ${fails} failed, ${Math.round((performance.now() - t0) / 1000)} s`;
  log($("status").textContent, fails ? "bad" : "ok");
  busy = false;
}

async function check() {
  if (busy) return;
  busy = true;
  $("log").textContent = "";
  const old = await fetch("/test-references/manifest.json", { cache: "no-store" }).then((r) => (r.ok ? r.json() : null)).catch(() => null);
  if (!old) { log("no manifest yet: capture first", "bad"); busy = false; return; }
  const byName = new Map(old.items.map((it) => [it.name, it]));
  const list = jobs(true).filter((j) => byName.has(fileName(j)));
  let worst = 0, bad = 0;
  for (const [n, j] of list.entries()) {
    const name = fileName(j);
    $("status").textContent = `${n + 1} / ${list.length} · ${name}`;
    try {
      const { blob } = await still(j);
      const m = await measure(blob, ...j.size);
      const { ratio, diff } = compare(m, byName.get(name));
      worst = Math.max(worst, diff);
      const ok = Math.abs(ratio - 1) < 0.005 && diff < 0.005;
      if (!ok) bad++;
      log(`${name}  light ×${ratio.toFixed(4)}  grid ${(diff * 100).toFixed(2)}%`, ok ? "ok" : "bad");
    } catch (e) {
      bad++;
      log(`${name}  FAILED: ${e.message}`, "bad");
    }
  }
  $("status").textContent = `checked ${list.length}: ${bad} differ, worst grid difference ${(worst * 100).toFixed(2)}%`;
  log($("status").textContent, bad ? "bad" : "ok");
  busy = false;
}

// small copies again from the full-size stills (no drawing): after changing their format or size
async function remakeSmall() {
  if (busy) return;
  busy = true;
  $("log").textContent = "";
  const man = await fetch("/test-references/manifest.json", { cache: "no-store" }).then((r) => r.json());
  for (const [n, it] of man.items.entries()) {
    $("status").textContent = `${n + 1} / ${man.items.length} · ${it.name}`;
    const blob = await fetch(`/test-references/full/${it.name}.png`).then((r) => r.blob());
    const m = await measure(blob);
    await save("small", it.name + ".webp", m.small);
  }
  $("status").textContent = `remade ${man.items.length} small copies`;
  log($("status").textContent, "ok");
  busy = false;
}

$("all").onclick = () => run(false);
$("defaults").onclick = () => run(true);
$("live").onclick = () => run(false, true);
$("check").onclick = () => check();
// for scripted runs: ?run=all|defaults|check starts it on load; ?only=<wallpaper id> fills "only"
const auto = new URLSearchParams(location.search).get("run");
if (new URLSearchParams(location.search).has("only")) $("only").value = new URLSearchParams(location.search).get("only");
if (auto === "all") run(false);
else if (auto === "defaults") run(true);
else if (auto === "live") run(false, true);
else if (auto === "check") check();
else if (auto === "small") remakeSmall();
window.__refs = { jobs, variants, run, check };
$("small").onclick = () => remakeSmall();
