// The page every wallpaper window loads (wallpapers/host.html).
//
// One window can cover several monitors (on Windows, when they share a
// display scale: one webview instead of one per monitor saves ~100 MB each).
// This page puts one frame per monitor, at that monitor's spot, each showing
// the wallpaper. Same-origin frames share this page's process, so a second
// monitor costs a frame (~10-20 MB), not a whole browser page.
//
// The app passes the layout in window.__AFTERGLOW__ (an initialization
// script, see src-tauri/src/host.rs):
//   { wall: "jellyfish", query: "tint=cool", screens: [[x, y, w, h], ...] }
// screens are CSS px relative to this window. Without it (opened in a
// browser), one frame fills the page.
//
// The app's "cursor" and "paused" events arrive here and are passed on to the
// frames with postMessage (src/wallpapers/common.js listens for them); a
// "wallpaper" event ({ wall, query }) swaps the page every frame shows.

const config = window.__AFTERGLOW__ ?? {};
let log = () => {}; // set below, in the app
const screens = Array.isArray(config.screens) && config.screens.length ? config.screens : [[0, 0, innerWidth, innerHeight]];

// The page a frame shows: only known-looking names and options get through
function pageFor(wall, query) {
  const name = /^[a-z-]+$/.test(wall ?? "") ? wall : "jellyfish";
  const q = /^[a-z0-9=&-]*$/i.test(query ?? "") && query ? `?${query}` : "";
  return `/wallpapers/${name}.html${q}`;
}

// the hover clock in a corner of each monitor (hoverclock.js)
import { hoverClock } from "./hoverclock.js";
// A frame's iframe; made again from scratch after being emptied (see hidden())
function iframeFor({ x, y, w, h }, src) {
  const f = document.createElement("iframe");
  Object.assign(f.style, { left: `${x}px`, top: `${y}px`, width: `${w}px`, height: `${h}px` });
  f.src = src;
  f.setAttribute("aria-hidden", "true");
  return f;
}
const frames = screens.map(([x, y, w, h]) => {
  const fr = { x, y, w, h };
  fr.f = iframeFor(fr, pageFor(config.wall, config.query));
  // keeps the frame's place among the page's layers while it's taken out
  fr.slot = document.createComment("frame");
  document.body.append(fr.slot, fr.f);
  return fr;
});

// the wallpaper's palette (?tint=), for the clock's "match the wallpaper" colours
const tintOf = (query) => new URLSearchParams(query ?? "").get("tint") ?? "";
const clock = hoverClock(frames, config.clock ?? {}, { wall: config.wall, tint: tintOf(config.query) });
let wallNow = config.wall;
let cornersOn = config.hover?.on ?? true;
const hideClock = () => clock.setHidden(wallNow === "clock" || !cornersOn);
hideClock(); // the clock wallpaper is a clock already; corners may be off

// What's playing, in a corner (nowplaying.js). Rest on the cover to pause or play.
// In a browser, ?np shows a sample song (made up here, no real cover).
import { nowPlaying } from "./nowplaying.js";
let toggleMedia = () => {};
const music = nowPlaying(frames, config.nowplaying ?? {}, { toggle: () => toggleMedia() });
if (!("__TAURI_INTERNALS__" in window) && new URLSearchParams(location.search).has("np")) {
  music.configure({ on: true, show: "always" });
  const sample = { player: "sample", player_name: "Sample", title: "Low Tide", artist: "Harbour Lights", album: "", playing: true, position_ms: 30000, length_ms: 214000, at: Date.now(), cover: "", song: "sample" };
  music.setTrack({ ...sample }); // a copy: the card compares with what it was given last
  toggleMedia = () => {
    sample.position_ms = Math.min(sample.length_ms, sample.position_ms + (sample.playing ? Date.now() - sample.at : 0));
    sample.at = Date.now();
    sample.playing = !sample.playing;
    music.setTrack({ ...sample });
  };
  window.__afterglowMusic = { music, toggle: () => toggleMedia() }; // dev aid
}

// Hover corners: rest in a corner for an action (hovercorners.js, hover.rs).
// Not in the clock's or the now-playing card's corner. In a browser, ?hover
// puts "quiet" top-left and "next" bottom-right, with a stand-in state.
import { hoverCorners } from "./hovercorners.js";
// corners switched off (Settings → corners): the clock, the card and the
// corner actions all hide, their layout kept
let clockCfg = { on: true, corner: "top-right", ...(config.clock ?? {}) };
let musicCfg = { on: false, corner: "bottom-right", ...(config.nowplaying ?? {}) };
if (!cornersOn) music.configure({ ...musicCfg, on: false }); // corners off at start: no card
const takenCorners = () => [clockCfg.on && clockCfg.corner, musicCfg.on && musicCfg.corner].filter(Boolean);
const tryHover = !("__TAURI_INTERNALS__" in window) && new URLSearchParams(location.search).has("hover");
const fake = { quiet: false, paused: false, awake: false, media: null, waiting: 2 };
let hoverState = async () => ({ ...fake });
let hoverAct = async (action) => {
  if (action === "quiet") return (fake.quiet = !fake.quiet) ? "quiet for 1 h" : "quiet off";
  return action;
};
const corners = hoverCorners(frames, tryHover ? { corners: { "top-left": "quiet", "bottom-right": "next" } } : (config.hover ?? {}), {
  state: () => hoverState(),
  act: (action) => hoverAct(action),
  taken: takenCorners,
  wall: { wall: config.wall, tint: tintOf(config.query) },
});
if (tryHover) window.__afterglowHover = { corners, fake }; // dev aid

// OLED care: a slow shift, and black instead of a frozen picture (oled.js).
// In a browser, ?oled switches it on (dark after 2 s paused).
import { oledCare } from "./oled.js";
const tryOled = !("__TAURI_INTERNALS__" in window) && new URLSearchParams(location.search).has("oled");
const oled = oledCare(frames, { on: tryOled }, { darkAfter: tryOled ? 2000 : undefined, log: (msg) => log(msg) });

// Settings or the tray picked another wallpaper: swap every frame's page
function show({ wall, query }) {
  clock.setWall({ wall, tint: tintOf(query) });
  corners.setWall({ wall, tint: tintOf(query) });
  wallNow = wall;
  hideClock();
  const src = pageFor(wall, query);
  frames.forEach((fr) => {
    if (fr.unloaded) fr.want = src; // shown when the desktop is back
    else if (fr.f.getAttribute("src") !== src) fr.f.src = src;
  });
}

const send = (frame, msg) => frame.f.contentWindow?.postMessage(msg, location.origin);
let under = null; // the frame the cursor is over

function cursor(p) {
  const hit = p ? frames.find((fr) => p.x >= fr.x && p.y >= fr.y && p.x < fr.x + fr.w && p.y < fr.y + fr.h) : null;
  if (under && under !== hit) send(under, { type: "cursor", at: null });
  // the picture may be shifted (OLED care): the wallpaper hears its own coordinates
  const [dx, dy] = oled.shift();
  if (hit) send(hit, { type: "cursor", at: { x: p.x - hit.x - dx, y: p.y - hit.y - dy } });
  under = hit ?? null;
  clock.cursor(p);
  music.cursor(p);
  corners.cursor(p);
}

// Pause: the app sends one flag per frame (a monitor hidden behind app
// windows pauses on its own), or a single flag for all of them
function pause(p) {
  frames.forEach((fr, i) => {
    const value = Array.isArray(p) ? !!p[i] : !!p;
    if (fr.paused === value) return;
    fr.paused = value;
    send(fr, { type: "paused", value });
  });
  oled.paused();
}
// Memory: a monitor nobody can see (covered by windows, a fullscreen app on
// it, or OLED care's black cover) for a while loses its iframe, which gives
// back that wallpaper's page and the GPU memory it drew with (a lot, for a
// heavy one like star trails); a fresh one is made, faded in, when the
// desktop shows. Only for those reasons: a tray Pause or battery pause
// leaves a frozen picture on view, so it stays. The app sends one "hidden"
// flag per frame with every pause tick (host.rs apply_pause). When every
// monitor of this window is out of sight, the app closes the whole window
// instead (host.rs sleep_wall), which frees far more.
const UNLOAD_AFTER = (config.unload_secs ?? 300) * 1000;
function hidden(flags) {
  const now = performance.now();
  frames.forEach((fr, i) => {
    const away = !!(Array.isArray(flags) ? flags[i] : flags);
    if (!away) {
      fr.hiddenSince = null;
      if (fr.unloaded) {
        fr.unloaded = false;
        const f = iframeFor(fr, fr.want);
        // where OLED care has moved the picture to, and faded in once loaded
        Object.assign(f.style, { translate: fr.f.style.translate, clipPath: fr.f.style.clipPath, opacity: "0" });
        fr.f = f;
        wire(fr, i);
        fr.slot.after(f);
        log(`frame ${i} loaded again`);
      }
      return;
    }
    fr.hiddenSince ??= now;
    if (!fr.unloaded && UNLOAD_AFTER >= 0 && now - fr.hiddenSince >= UNLOAD_AFTER) {
      fr.unloaded = true;
      fr.want = fr.f.getAttribute("src");
      fr.watch?.disconnect();
      fr.f.remove();
      log(`frame ${i} unloaded: hidden for ${Math.round((now - fr.hiddenSince) / 1000)} s`);
    }
  });
}

// Reactions (pulse, count, flash, lanterns) go to every frame. The latest
// count and lanterns are kept, so a frame that loads later (another
// wallpaper, a new monitor) starts with them; pulses and flashes that reach
// an emptied frame wait for it (a paused wallpaper plays them on its return).
let count = null;
let lanterns = null;
// Echo (settings.echo): each frame is told on load and on every change
let echo = !!config.echo;
const setEcho = (on) => {
  echo = !!on;
  frames.forEach((fr) => send(fr, { type: "echo", on: echo }));
};
function reaction(r) {
  if (r?.type === "count") count = r;
  if (r?.type === "lanterns") lanterns = r;
  frames.forEach((fr) => {
    if (!fr.unloaded) return send(fr, { type: "reaction", reaction: r });
    if (r?.type !== "count" && r?.type !== "lanterns") (fr.held ??= []).push(r);
    if (fr.held?.length > 12) fr.held.shift();
  });
}
window.__afterglowReact = reaction; // dev aid: fire a reaction from the console
if (tryOled) window.__afterglowOled = { oled, pause }; // dev aid

// The app's log gets a line per reaction: received here, handled by a frame
// (these windows sit behind the desktop icons, out of the inspector's reach).
// Development builds only: in the released app they were three quarters of
// the log (the app's own "signal -> ..." line says what was sent).
const CHATTY = import.meta.env.DEV;
if ("__TAURI_INTERNALS__" in window)
  import("@tauri-apps/api/core").then(({ invoke }) => (log = (msg) => invoke("wall_log", { msg }).catch(() => {})));
// A frame says you've seen an app's lantern (rested the cursor on it)
let seen = () => {};
if ("__TAURI_INTERNALS__" in window)
  import("@tauri-apps/api/core").then(({ invoke }) => (seen = (source) => invoke("dismiss_lantern", { source }).catch(() => {})));
addEventListener("message", (e) => {
  if (e.origin === location.origin && e.data?.type === "seen" && typeof e.data.source === "string") seen(e.data.source.slice(0, 80)); // a job's is "job:" + an id of up to 64 (jobs.rs valid_id): cut at 32, a job's light never went out
  if (CHATTY && e.origin === location.origin && e.data?.type === "reacted") log(`frame ${e.data.page} handled ${e.data.reaction} (${e.data.handlers} handler)`);
});

// Settings → performance shows what really draws each monitor: wallpapers put it in
// data-renderer, which changes when the GPU fails and the CPU takes over
let reportRenderer = () => {};
function watchRenderer(fr, i) {
  const root = fr.f.contentDocument?.documentElement;
  if (!root) return;
  const tell = () => {
    reportRenderer(i, root.dataset.renderer ?? "");
    // the big jellyfish's hue, for the clock and the corners
    const hue = root.dataset.hue === undefined ? null : Number(root.dataset.hue);
    clock.setHue(i, hue);
    corners.setHue(i, hue);
  };
  fr.watch?.disconnect();
  fr.watch = new MutationObserver(tell);
  fr.watch.observe(root, { attributes: true, attributeFilter: ["data-renderer", "data-hue"] });
  tell();
}
if ("__TAURI_INTERNALS__" in window)
  import("@tauri-apps/api/core").then(({ invoke }) => {
    reportRenderer = (index, renderer) => invoke("wall_renderer", { index, renderer }).catch(() => {});
    frames.forEach((fr, i) => watchRenderer(fr, i));
  });

// Every load of a frame's iframe (a new wallpaper, or a fresh iframe after
// being emptied): what draws it, its state, and a fade-in if it was emptied
function wire(fr, i) {
  const f = fr.f;
  f.addEventListener("load", () => {
    watchRenderer(fr, i);
    send(fr, { type: "paused", value: !!fr.paused });
    send(fr, { type: "echo", on: echo });
    if (count) send(fr, { type: "reaction", reaction: count });
    if (lanterns) send(fr, { type: "reaction", reaction: lanterns });
    for (const r of fr.held?.splice(0) ?? []) send(fr, { type: "reaction", reaction: r });
    if (f.style.opacity === "0") {
      f.style.transition = "opacity 0.8s";
      requestAnimationFrame(() => (f.style.opacity = "1"));
    }
  });
}
frames.forEach(wire);

if ("__TAURI_INTERNALS__" in window) {
  import("@tauri-apps/api/webviewWindow").then(({ getCurrentWebviewWindow }) => {
    const win = getCurrentWebviewWindow();
    win.listen("cursor", ({ payload }) => cursor(payload));
    win.listen("paused", ({ payload }) => pause(payload));
    win.listen("hidden", ({ payload }) => hidden(payload));
    win.listen("wallpaper", ({ payload }) => show(payload));
    win.listen("echo", ({ payload }) => setEcho(payload));
    win.listen("oled", ({ payload }) => oled.configure(payload ?? {}));
    win.listen("clock", ({ payload }) => {
      clockCfg = { ...clockCfg, ...(payload ?? {}) };
      clock.configure(payload ?? {});
    });
    win.listen("hover", ({ payload }) => {
      corners.configure(payload ?? {});
      cornersOn = payload?.on ?? true;
      hideClock();
      music.configure({ ...musicCfg, on: musicCfg.on && cornersOn });
    });
    win.listen("nowplaying", ({ payload }) => music.setTrack(payload ?? null));
    win.listen("nowplaying-prefs", ({ payload }) => {
      musicCfg = { ...musicCfg, ...(payload ?? {}) };
      music.configure({ ...musicCfg, on: musicCfg.on && cornersOn });
    });
    win.listen("reaction", ({ payload }) => {
      if (CHATTY) log(`host got ${payload?.type} for ${frames.length} frame(s)`);
      reaction(payload);
    });
  });
  // the count when this window opened (after a monitor change, say)
  import("@tauri-apps/api/core")
    .then(({ invoke }) => invoke("signal_state"))
    .then((n) => n > 0 && reaction({ type: "count", n }))
    .catch(() => {});
  // what a hover corner would do, and doing it
  import("@tauri-apps/api/core").then(({ invoke }) => {
    hoverState = () => invoke("hover_state");
    hoverAct = (action) => invoke("hover_action", { action });
  });
  // what's playing, and how to pause it
  import("@tauri-apps/api/core").then(({ invoke }) => {
    toggleMedia = () => invoke("now_playing_toggle").catch(() => {});
    invoke("now_playing_state")
      .then((st) => st?.track && music.setTrack(st.track))
      .catch(() => {});
  });
  // and the lanterns
  import("@tauri-apps/api/core")
    .then(({ invoke }) => invoke("lantern_state"))
    .then((items) => items?.length && reaction({ type: "lanterns", items }))
    .catch(() => {});
} else {
  // in a browser: ?echo switches echo on
  if (new URLSearchParams(location.search).has("echo")) echo = true;
  // in a browser: the real mouse, and Ctrl (for corners that need it)
  let lastP = null;
  addEventListener("pointermove", (e) => cursor((lastP = { x: e.clientX, y: e.clientY, ctrl: e.ctrlKey })));
  for (const type of ["keydown", "keyup"]) addEventListener(type, (e) => e.key === "Control" && lastP && cursor((lastP = { ...lastP, ctrl: e.type === "keydown" })));
  document.documentElement.addEventListener("mouseleave", () => cursor(null));
}
