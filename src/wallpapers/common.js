// Shared by every wallpaper page (wallpapers/*.html): URL options, the
// cursor for hover effects, colour helpers and still mode, plus what the app
// sends:
//   - the cursor arrives from the app (Rust polls it and emits "cursor"),
//     because a window behind the desktop icons gets no mouse events
//   - pause/resume from the app ("paused" event: fullscreen game, battery,
//     or the tray's Pause), so a paused wallpaper uses no CPU at all
// In the app, wallpapers run inside frames of wallpapers/host.html (one per
// monitor), which passes both on with postMessage. Opened directly in a
// browser (bun run dev), the DOM's own pointer events are used and nothing is
// ever paused, so wallpapers can be developed there.
//
// URL options every wallpaper understands:
//   ?size=<0.3-2.5> scale of the main object (1 = default)
//   ?preview        low frame rate (thumbnails)
//   ?hover=0        no hover effects (see `pointer` below)
//   ?still=<id>&at=<seconds>  draw one frame at that moment (device pixel
//                   ratio 1) and post it to the parent page as a PNG blob

import "@fontsource/jetbrains-mono/400.css";
import "@fontsource/jetbrains-mono/700.css";
import "../brand.css";
import "./wallpaper.css";

export const params = new URLSearchParams(location.search);
// Inside a frame (host.html in the app, or a dev tool): cursor and pause come
// from the parent page
const FRAMED = window.parent !== window;

// ---- still mode ----
export const STILL = params.has("still");
export const STILL_AT = (() => {
  const v = parseFloat(params.get("at"));
  return v >= 0 && v < 1e7 ? v : 40;
})();
// The font has to be loaded before drawing (a canvas doesn't trigger the load)
export async function fontReady() {
  try {
    await document.fonts.load('700 20px "JetBrains Mono"');
    await document.fonts.ready;
  } catch {}
}
export function sendStill(canvas) {
  canvas.toBlob((blob) => parent.postMessage({ still: params.get("still"), blob }, location.origin), "image/png");
}

// A character cell's width or height (CSS px) as a whole number of device
// pixels. With a fractional one (7.14 px, say) every few cells get an extra
// empty pixel, which shows as black lines across (or down) the picture
export const wholePx = (px, dpr) => Math.max(1, Math.round(px * dpr)) / dpr;

// ---- the cursor, for hover effects ----
// pointer: x, y in CSS px within this window, on (over this screen), at (time
// of the last move, ms), vx, vy (smoothed velocity, px/s). Every wallpaper
// must look complete without its hover effect.
export const HOVER = !STILL && !params.has("preview") && params.get("hover") !== "0" && !matchMedia("(prefers-reduced-motion: reduce)").matches;
// a wallpaper's own hover effect (?fx=0: none; the cursor still marks waiting apps as seen)
export const HOVER_FX = HOVER && params.get("fx") !== "0";
export const pointer = { x: -1, y: -1, on: false, at: -1e9, vx: 0, vy: 0 };
function movePointer(x, y) {
  const now = performance.now();
  if (pointer.on) {
    const dt = Math.max(8, now - pointer.at) / 1000;
    pointer.vx = pointer.vx * 0.5 + ((x - pointer.x) / dt) * 0.5;
    pointer.vy = pointer.vy * 0.5 + ((y - pointer.y) / dt) * 0.5;
  }
  Object.assign(pointer, { x, y, on: true, at: now });
}
// Seconds since the cursor last moved
export const stillFor = () => (performance.now() - pointer.at) / 1000;

// ---- pause ----
let paused = false;
const resumers = [];
export const isPaused = () => paused;
// Call fn once when the wallpaper is resumed (used to restart the frame loop)
export const whenResumed = (fn) => resumers.push(fn);
let pausedAt = 0;
function setPaused(p) {
  if (p && !paused) pausedAt = performance.now();
  // the desktop is showing again after a while hidden: you're likely looking (echo)
  const back = paused && !p && performance.now() - pausedAt > 2000;
  paused = p;
  if (!p) resumers.splice(0).forEach((fn) => fn());
  if (back) echoLook();
}

// ---- frame pacing ----
// Call draw(now) `fps` times a second; stops completely while paused.
//
// macOS: frames are drawn from a timer, not requestAnimationFrame: asking on every
// screen refresh and skipping most of them is much dearer than it looks on
// macOS, and even one request per frame costs (GPU power for the big
// jellyfish at 15 fps, MacBook Air M5: about 0.5 W every refresh, 0.4 W one
// request per frame, 0.27 W from a timer; 0.15 W with AfterGlow quit).
//
// Frames stay a whole number of refreshes apart (every 2nd at 60 Hz, 4th at
// 120 Hz, 5th at 144 Hz), so each is up the same time. The refresh interval
// is the median of the first second's animation frames (robust to jitter).
// Each frame aims at the middle of a refresh interval, so a timer a few ms
// off still lands in the same one; the aim is corrected every 10 s.
//
// Windows (and anything else): the animation-frame loop, see paceOnRefresh.
const REALIGN_MS = 10_000;
const TIMER_PACING = /Mac/.test(navigator.userAgent);
export function paceFrames(fps, draw) {
  if (!TIMER_PACING) return paceOnRefresh(fps, draw);
  const target = 1000 / fps;
  let refresh = 0, step = target, due = 0, aligned = 0;

  // the first second: animation frames, drawing at the target rate meanwhile
  let ticks = [], prev = 0;
  function measure(now) {
    if (paused) {
      prev = 0;
      return whenResumed(() => requestAnimationFrame(measure));
    }
    if (prev) ticks.push(now - prev);
    prev = now;
    if (!document.hidden && now >= due - 2) {
      due = now - due > target * 2 ? now + target : due + target;
      draw(now);
    }
    if (ticks.length < 60) return requestAnimationFrame(measure);
    const r = ticks.sort((a, b) => a - b)[30];
    refresh = r > 3 && r < 40 ? r : 1000 / 60;
    step = Math.max(1, Math.round(target / refresh)) * refresh;
    align(now);
  }

  // a refresh happened at `now`: the next frame is due half a refresh before
  // the one that is a whole step away
  function align(now) {
    if (paused) return whenResumed(() => requestAnimationFrame(align));
    aligned = now;
    due = now + step - refresh / 2;
    sleep();
  }
  function sleep() {
    setTimeout(tick, Math.max(0, due - performance.now()));
  }
  function tick() {
    if (paused) return whenResumed(() => requestAnimationFrame(align));
    const now = performance.now();
    if (!document.hidden) draw(now);
    if (now - aligned > REALIGN_MS) return requestAnimationFrame(align);
    due += step;
    while (due < now) due += step; // resync after a stall, keeping the aim
    sleep();
  }
  requestAnimationFrame(measure);
}

// Ask on every refresh and draw on the ones that are due. Timers were late by
// up to about 16 ms in WebView2 on Windows: at 30 fps the intervals between
// frames ran from 19 to 47 ms, against 32 to 34 ms with this loop (Windows 11,
// 360 Hz and 100 Hz monitors).
//
// But asking on EVERY refresh is a wake-up per refresh for nothing (360 a
// second on a 360 Hz monitor, to draw 30). So after a frame the loop sleeps on
// a timer for most of the wait and only asks on each refresh for the last
// LEAD ms, which is more than a timer is ever late by: the frame still lands
// on the refresh it was due on.
const LEAD = 20;
function paceOnRefresh(fps, draw) {
  const target = 1000 / fps;
  let step = target, due = 0, prev = 0;
  const ticks = [];
  function tick(now) {
    if (paused) {
      prev = 0;
      return whenResumed(() => requestAnimationFrame(tick));
    }
    if (prev && ticks.length < 60) {
      ticks.push(now - prev);
      if (ticks.length === 60) {
        // whole refreshes per frame. Above about 330 Hz the 0.1 ms clock is
        // too coarse to measure one, and the plain target is close enough
        const r = ticks.slice().sort((a, b) => a - b)[30];
        if (r > 3 && r < 40) step = Math.max(1, Math.round(target / r)) * r;
      }
    }
    prev = now;
    if (document.hidden || now < due - 2) return requestAnimationFrame(tick);
    due = now - due > step * 2 ? now + step : due + step; // resync after a stall
    draw(now);
    // the refresh is measured first (asking on every one); then sleep
    const wait = due - performance.now() - LEAD;
    if (ticks.length < 60 || wait < 4) return requestAnimationFrame(tick);
    setTimeout(() => requestAnimationFrame(tick), wait);
  }
  requestAnimationFrame(tick);
}

// ---- reactions (signals.rs) ----
// { type: "pulse", colour: [r, g, b] (0..255), afterglow: seconds, source }
// { type: "count", n }   how many things are waiting, across all apps
// { type: "flash" }
// { type: "lanterns", items: [{ source, colour }] }   every app with something
//   waiting that you haven't seen: the whole list, on every change
// A wallpaper handles the ones it can (catalog.js lists which).
const reactionHandlers = [];
export const onReaction = (fn) => reactionHandlers.push(fn);
function react(r) {
  if (!r || typeof r.type !== "string") return;
  echoTrack(r);
  reactionHandlers.forEach((fn) => fn(r));
  // tell the host page it arrived (it logs to the app; see host.js)
  if (FRAMED) parent.postMessage({ type: "reacted", reaction: r.type, handlers: reactionHandlers.length, page: location.pathname }, location.origin);
}
// ---- echo (settings.echo, off unless the user turns it on) ----
// A waiting app's lantern swells again a few times: brighter and a little whiter
// for 1.6 s, then back to its steady colour. A short reminder, never a blink that
// goes on: a new message (a lantern lighting, or that app's latest message) gets
// five echoes 4 s apart, each softer, starting 3 s after it, then the lantern is
// still; when the desktop shows again after being hidden (echoLook: this frame
// unpaused after 2 s or more, see setPaused) every waiting app echoes once.
// One at a time: echoes are planned so no two apps' overlap, so with several
// apps waiting only one thing on the screen moves at once.
// Light only, never shape or motion, so every wallpaper can do it: ask
// echoOf(source) (0..1), brighten the lantern by ECHO_LIGHT x that and whiten its
// colour with echoWhite. The host sends { type: "echo", on }; in a browser, ?echo
// or the E key, and B for "back at the desktop". Off at reduced motion and in stills.
export const ECHO_LIGHT = 0.6;
let echoOn = params.has("echo") && params.get("echo") !== "0";
const echoQuiet = STILL || matchMedia("(prefers-reduced-motion: reduce)").matches;
const ECHO_LEN = 1.6, ECHO_GAP = 0.4, ECHO_SETTLE = 3, ECHO_EVERY = 4;
const ECHO_BURST = [1, 0.85, 0.7, 0.55, 0.4]; // a new message: five echoes, each softer
const ECHO_LOOK = 0.8; // back at the desktop: one each, this strong
const lanternSince = new Map(); // source -> seconds (performance clock) its lantern lit: the order for turns
let echoPlans = []; // { source, at (seconds), k (strength) }
const echoClock = () => performance.now() / 1000;
// Plan one echo, moved later until it overlaps no other planned echo (one at a time)
function planEcho(source, at, k) {
  for (let moved = true; moved; ) {
    moved = false;
    for (const p of echoPlans)
      if (at < p.at + ECHO_LEN + ECHO_GAP && p.at < at + ECHO_LEN + ECHO_GAP) {
        at = p.at + ECHO_LEN + ECHO_GAP;
        moved = true;
      }
  }
  echoPlans.push({ source, at, k });
}
// A new message: drop what was planned for the app, plan its burst
function echoBurst(source, t) {
  echoPlans = echoPlans.filter((p) => p.source !== source || p.at <= t);
  ECHO_BURST.forEach((k, i) => planEcho(source, t + ECHO_SETTLE + i * ECHO_EVERY, k));
}
// Back at the desktop: each waiting app echoes once, oldest first (unless one is coming anyway)
function echoLook() {
  const t = echoClock();
  const order = [...lanternSince].sort((a, b) => a[1] - b[1]).map(([s]) => s);
  for (const s of order) if (!echoPlans.some((p) => p.source === s && p.at > t)) planEcho(s, t + 0.6, ECHO_LOOK);
}
function echoTrack(r) {
  const t = echoClock();
  if (r.type === "lanterns" && Array.isArray(r.items)) {
    const now = new Set(r.items.map((l) => l?.source).filter((s) => typeof s === "string"));
    for (const s of [...lanternSince.keys()]) if (!now.has(s)) lanternSince.delete(s);
    echoPlans = echoPlans.filter((p) => now.has(p.source));
    for (const s of now)
      if (!lanternSince.has(s)) {
        lanternSince.set(s, t);
        echoBurst(s, t);
      }
  } else if (r.type === "pulse" && lanternSince.has(r.source)) echoBurst(r.source, t);
}
export function echoOf(source) {
  if (!echoOn || echoQuiet) return 0;
  const t = echoClock();
  if (echoPlans.length && echoPlans[0].at + ECHO_LEN < t - 5) echoPlans = echoPlans.filter((p) => p.at + ECHO_LEN > t);
  for (const p of echoPlans)
    if (p.source === source && t >= p.at && t < p.at + ECHO_LEN) return p.k * Math.sin((Math.PI * (t - p.at)) / ECHO_LEN) ** 2;
  return 0;
}
// a colour a quarter of the way to white at the top of an echo (top: 1 for 0..1 colours, 255 for bytes)
export const echoWhite = (rgb, e, top = 1) => (e > 0 ? rgb.map((v) => v + (top - v) * 0.25 * e) : rgb);

// You rested the cursor on an app's lantern: tell the app it's been seen
// (host.js -> signals.rs dismiss_lantern; the app sends the new list back)
let testLanterns = []; // in a browser, the L / K keys' lanterns
export function seenLantern(source) {
  if (FRAMED) parent.postMessage({ type: "seen", source }, location.origin);
  else {
    testLanterns = testLanterns.filter((l) => l.source !== source);
    react({ type: "lanterns", items: testLanterns });
  }
}

if (FRAMED) {
  // { type: "cursor", at: { x, y } | null } in CSS px within this frame,
  // { type: "paused", value: bool }, { type: "reaction", reaction }
  addEventListener("message", (e) => {
    if (e.origin !== location.origin || e.source !== window.parent) return;
    const d = e.data;
    if (d?.type === "cursor" && HOVER) {
      if (d.at) movePointer(d.at.x, d.at.y);
      else pointer.on = false;
    } else if (d?.type === "paused") setPaused(!!d.value);
    else if (d?.type === "reaction") react(d.reaction);
    else if (d?.type === "echo") echoOn = !!d.on;
  });
} else if (!STILL) {
  // Opened directly in a browser: keys fire reactions, for tuning them
  //   P pulse (brand green), G pulse (another colour), F flash,
  //   C or + three more waiting, - three fewer, X none waiting
  //   L light another app's lantern (and pulse it), K all lanterns out
  //   E echo on / off, B back at the desktop (each waiting app echoes once)
  let count = 0;
  const TEST_APPS = [
    ["whatsapp", [37, 211, 102]],
    ["gmail", [234, 67, 53]],
    ["slack", [224, 30, 90]],
    ["discord", [88, 101, 242]],
    ["spotify", [29, 185, 84]],
  ];
  addEventListener("keydown", (e) => {
    const k = e.key.toLowerCase();
    if (k === "l") {
      const next = TEST_APPS.find(([s]) => !testLanterns.some((l) => l.source === s));
      if (!next) return;
      testLanterns = [...testLanterns, { source: next[0], colour: next[1] }];
      react({ type: "lanterns", items: testLanterns });
      react({ type: "pulse", colour: next[1], afterglow: 4, source: next[0] });
    } else if (k === "k") react({ type: "lanterns", items: (testLanterns = []) });
    else if (k === "p") react({ type: "pulse", colour: [51, 255, 153], afterglow: 4, source: "test" });
    else if (k === "g") react({ type: "pulse", colour: [234, 67, 53], afterglow: 4, source: "test" });
    else if (k === "f") react({ type: "flash" });
    else if (k === "e") console.info(`echo ${(echoOn = !echoOn) ? "on" : "off"}`);
    else if (k === "b") echoLook();
    else if (k === "c" || k === "+" || k === "=") react({ type: "count", n: (count += 3) });
    else if (k === "-") react({ type: "count", n: (count = Math.max(0, count - 3)) });
    else if (k === "x") react({ type: "count", n: (count = 0) });
  });
}
if (!FRAMED && HOVER) {
  addEventListener("pointermove", (e) => movePointer(e.clientX, e.clientY));
  document.addEventListener("pointerleave", () => (pointer.on = false));
  document.documentElement.addEventListener("mouseleave", () => (pointer.on = false));
  addEventListener("blur", () => (pointer.on = false));
}

// A brand colour variable as [r, g, b]. Let the browser resolve it rather
// than parsing hex: production builds minify #000000 to #000.
export function cssRGB(varName) {
  const probe = document.createElement("span");
  probe.style.color = `var(${varName})`;
  document.body.appendChild(probe);
  const m = getComputedStyle(probe).color.match(/[\d.]+/g);
  probe.remove();
  return m ? m.slice(0, 3).map(Number) : [0, 0, 0];
}

export function num(name, fallback, min, max) {
  const v = parseFloat(params.get(name));
  return v >= min && v <= max ? v : fallback;
}

// Small seeded random, so random layouts look the same every load
export function seeded(seed) {
  return () => {
    seed |= 0;
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
// Stable 0..1 noise for a cell (and an optional time bucket)
export const hash = (x, y, z = 0) => {
  let h = Math.imul(x, 374761393) + Math.imul(y, 668265263) + Math.imul(z, 2147483647);
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
};
