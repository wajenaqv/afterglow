// Aurora: standing under the northern lights, looking up at a sky full of curtains.
//
// Take two (owner, 2026-12-03: the first version "does not even look like an
// aurora"; picked look B from docs/ideas/aurora-v2-mockup.html). An aurora is a
// SHEET of upright rays hanging from a folded line about 100 km up. So each
// curtain here is a real sheet in 3D: its foot is a folded curve on the plane one
// unit up (1 unit ~ 100 km), each sample along it sends a ray straight up, and
// every point of every ray is projected through the camera and its light added
// into the character cell it lands in (spread over the four nearest cells). What
// makes it read as an aurora then comes by itself: the rays lean towards the
// point overhead, a fold seen edge-on piles light up into a bright crease, far
// curtains are short and thin near the bottom, the lower edge is sharp and the
// top fades. Five curtains at different distances (the owner's first photo):
// green low, magenta higher (one curtain mostly magenta), violet at the top, a
// thin pink lower edge where it's strongest.
//
// Motion: the folds travel along each curtain, the rays drift and flicker,
// brighter stretches flow along now and then; each ray has its own height.
//
// Characters follow the rays: | / \ by where the ray through the cell leans,
// ' : ! by strength, only where the light is bright; a blurred wash of the same
// light glows behind them. Stars where it's dark.
//
// One piece of maths, twice: `ray()`/`step()` in JS (the CPU renderer) and
// SPLAT_VS in GLSL (the GPU renderer draws every ray point as a 2x2 point into
// a cell-sized float texture, weighted like the CPU's spread). Keep them in step
// and compare ?render=cpu with ?render=gpu after any change.
//
// Reactions (signals.rs): a message is a surge of the app's colour flowing
// along every curtain, leaving a faint trace of the colour that fades over the
// afterglow. A waiting app is a few rays of the third curtain burning in its
// colour, brighter, breathing; they hang from the curtain, so they fold and
// drift with it. Rest the cursor on them for 0.8 s and they're seen: they drain
// back into the aurora. A message for a waiting app flares its rays instead. A
// flash brightens the whole sky.
//
// Options: ?tint=natural|ribbon|green (ribbon: teal curtains)
// ?flow=calm|lively  ?debug (window.__aurora(), __auroraStep(t))

import { params, hash, cssRGB, STILL, STILL_AT, HOVER, pointer, seenLantern, fontReady, sendStill, paceFrames, wholePx, num } from "./common.js";
import { AURORA } from "./palettes.js";
import { wantGPU } from "./gpu.js";
import { GLYPH_GLSL, QUAD_VS, buildAtlas, compile, floatTex, gpuContext } from "./glyph-atlas.js";
import { trackApps, now as clock } from "./waiting.js";

const reduced = !STILL && matchMedia("(prefers-reduced-motion: reduce)").matches;
const preview = params.has("preview");

const TINT = params.get("tint");
const SET = AURORA[TINT] ?? AURORA.natural;
const NATURAL = SET === AURORA.natural ? 1 : 0; // only the natural sky has the pink lower edge
const FLOW = { calm: 0.6, lively: 1.8 }[params.get("flow")] ?? 1;

// ---- the view ----
const PITCH = (34 * Math.PI) / 180, FOV = (66 * Math.PI) / 180; // looking up 34 degrees, 66 degrees tall
const SP = Math.sin(PITCH), CP = Math.cos(PITCH);
// ---- the curtains ----
// Each: its foot's base line at distance z, turned by yaw, `span` each way; folded
// sideways by two travelling waves (a1, k1, w1 and a2, k2, w2, w in turns a unit
// of T); L its rays' height; gain its light; mag: mostly magenta; speed: how fast
// its rays drift along it.
const CURTAINS = [
  { z: 1.6, yaw: -0.3, span: 7, a1: 0.35, k1: 1.4, w1: 0.12, a2: 0.12, k2: 3.1, w2: -0.2, L: 1.3, gain: 0.9, mag: 0, speed: 0.3 },
  { z: 2.6, yaw: 0.22, span: 10, a1: 0.5, k1: 0.9, w1: -0.08, a2: 0.2, k2: 2.3, w2: 0.15, L: 1.1, gain: 1, mag: 1, speed: 0.25 },
  { z: 3.8, yaw: -0.05, span: 13, a1: 0.6, k1: 0.7, w1: 0.03, a2: 0.2, k2: 1.9, w2: -0.05, L: 1.0, gain: 0.8, mag: 0, speed: 0.22 },
  { z: 6, yaw: 0.15, span: 18, a1: 0.8, k1: 0.5, w1: -0.05, a2: 0.3, k2: 1.4, w2: 0.09, L: 0.8, gain: 0.6, mag: 0, speed: 0.2 },
  { z: 10, yaw: -0.1, span: 28, a1: 1.2, k1: 0.3, w1: 0.04, a2: 0.4, k2: 0.9, w2: -0.06, L: 0.7, gain: 0.45, mag: 0, speed: 0.18 },
];
const GAIN = 1.1;
const STEPS = 40; // points up each ray (plus 2 just under its foot, for a soft lower edge)
const LAMP_ON = 2; // waiting apps' rays hang from the third curtain (its folds travel slowly, so they stay under a resting cursor)
const MAX_LAMPS = 8, MAX_MSG = 4;
// where waiting apps' rays hang, as shares of the screen's width (clear of the left fifth)
const SPOTS = [0.62, 0.82, 0.42, 0.72, 0.92, 0.52, 0.34, 0.88];
const MSG_RUN = 4.5; // seconds a message's surge takes to flow along a curtain
// characters: by strength (1..5), leaning with the ray through the cell
const GLYPHS = ".':!|/\\-~=+";
const RAMPS = [
  [0, 1, 2, 3, 4], // upright: . ' : ! |
  [0, 1, 2, 5, 5], // leaning right: . ' : / /
  [0, 1, 2, 6, 6], // leaning left: . ' : \ \
  [0, 7, 8, 7, 9], // flat: . - ~ - =
];
const MIN_LUM = 0.07; // characters only where it's this bright
const WASH = 0.42; // the glow behind the characters
const STAR_RATE = 0.012, STAR_RGB = [200 / 255, 215 / 255, 1];
const BX = 5, BY = 2; // the wash's blur reaches this many cells each way

const smooth = (a, b, v) => {
  const t = Math.min(1, Math.max(0, (v - a) / (b - a)));
  return t * t * (3 - 2 * t);
};
const clamp01 = (v) => Math.min(1, Math.max(0, v));
// value noise along a line: common.js hash at whole steps, eased between
function n1(x, seed) {
  const i = Math.floor(x);
  let f = x - i;
  f = f * f * (3 - 2 * f);
  const a = hash(i, seed, 77);
  return a + (hash(i + 1, seed, 77) - a) * f;
}

let dims = null; // { W, H, dpr, cw, ch, cols, rows, fontPx, font, Fp, expo, dens }

// a curtain's foot at s (x, z on the plane), at time T
function foot(c, s, T, out) {
  const cy = Math.cos(c.yaw), sy = Math.sin(c.yaw);
  const off = c.a1 * Math.sin(c.k1 * s + c.w1 * T * 6.2832) + c.a2 * Math.sin(c.k2 * s + c.w2 * T * 6.2832 + 1.3);
  out[0] = s * cy - sy * off;
  out[1] = c.z + s * sy + cy * off;
  return out;
}
// a point in the sky -> CSS px (false: behind you)
const P = [0, 0];
function project(x, y, z) {
  const cy = y * CP - z * SP, cz = y * SP + z * CP;
  if (cz < 0.05) return false;
  P[0] = dims.W / 2 + (x / cz) * dims.Fp;
  P[1] = dims.H / 2 - (cy / cz) * dims.Fp;
  return true;
}
const samples = (c) => Math.round((1400 + c.span * 90) * dims.dens);
// a ray's own height: the same at s in both renderers
const rayHeight = (c, ci, s, T) => c.L * (0.55 + 0.7 * n1((s - T * c.speed) * 3 + 40, 16 + ci));

// ---- reactions ----
const leaving = []; // rays fading out after being seen: { i, colour, t0 }
const apps = trackApps({ keep: MAX_MSG, onSeen: (a) => leaving.push({ i: a.i, colour: a.base, t0: clock() }) });
const lamps = []; // { source, col, lit, s, a, b (CSS px: its foot and high up it) }
let over = null; // the rays under the cursor: { source, at }
let spotS = []; // where along the lamp curtain each spot hangs (s)

// each spot: the place along the lamp curtain whose middle lands nearest its share of the width
function placeSpots() {
  const c = CURTAINS[LAMP_ON], f = [0, 0];
  spotS = SPOTS.map((share) => {
    let best = 1e9, at = 0;
    for (let s = -c.span * 0.8; s <= c.span * 0.8; s += 0.01) {
      foot(c, s, 0, f);
      if (!project(f[0], 1 + c.L * 0.35, f[1])) continue;
      if (P[1] < dims.H * 0.12 || P[1] > dims.H * 0.9) continue;
      const d = Math.abs(P[0] - dims.W * share);
      if (d < best) (best = d), (at = s);
    }
    return at;
  });
}

function readLamps() {
  lamps.length = 0;
  if (!dims) return;
  const c = CURTAINS[LAMP_ON], f = [0, 0];
  const place = (i, l) => {
    l.s = spotS[((i % MAX_LAMPS) + MAX_LAMPS) % MAX_LAMPS];
    foot(c, l.s, F.T, f);
    l.a = project(f[0], 1.02, f[1]) ? [P[0], P[1]] : [-1e4, -1e4];
    l.b = project(f[0], 1 + 0.9 * rayHeight(c, LAMP_ON, l.s, F.T), f[1]) ? [P[0], P[1]] : l.a;
    return l;
  };
  for (const a of apps.waiting) {
    if (lamps.length >= MAX_LAMPS) break;
    let lit = apps.lit(a);
    for (const m of apps.messages) if (m.source === a.source && m.i < 8) lit *= 1 + 1.2 * apps.glow(m); // its message flares it
    if (over?.source === a.source) lit *= 1 - 0.6 * Math.min(1, (performance.now() - over.at) / 800); // resting on it drains it
    lamps.push(place(a.i, { source: a.source, col: a.colour, lit }));
  }
  const tm = clock();
  for (let k = leaving.length - 1; k >= 0; k--) {
    const l = leaving[k], age = tm - l.t0;
    if (age > 1.5) leaving.splice(k, 1);
    else if (lamps.length < MAX_LAMPS) lamps.push(place(l.i, { source: null, col: l.colour, lit: 0.6 * (1 - age / 1.5) ** 2 }));
  }
  // seen: the cursor rested 0.8 s on the rays (anywhere from their foot to high up)
  if (!HOVER || !pointer.on) return void (over = null);
  const near = Math.max(24, 6 * dims.cw); // generous: the rays drift with the curtain
  const hit = lamps.find((l) => l.source && segDist(pointer.x, pointer.y, l.a, l.b) < near);
  if (!hit) over = null;
  else if (over?.source !== hit.source) over = { source: hit.source, at: performance.now() };
  else if (performance.now() - over.at > 800) {
    seenLantern(hit.source);
    over = null;
  }
}
function segDist(x, y, a, b) {
  const ex = b[0] - a[0], ey = b[1] - a[1], h = clamp01(((x - a[0]) * ex + (y - a[1]) * ey) / (ex * ex + ey * ey || 1));
  return Math.hypot(x - a[0] - ex * h, y - a[1] - ey * h);
}

// ---- the frame's numbers, shared by both renderers ----
// T: time scaled by the flow, wrapped so the GPU's floats keep their precision (a jump every few hours)
const F = { t: 20, T: 20, flash: 0, msg: new Float32Array(MAX_MSG * 4), msgK: new Float32Array(MAX_MSG), lamp: new Float32Array(MAX_LAMPS * 4), lampC: new Float32Array(MAX_LAMPS * 4) };
function setFrame(t) {
  F.t = t;
  F.T = (t * FLOW) % 20000;
  F.flash = apps.flash();
  if (F.flash < 0.004) F.flash = 0;
  apps.tidy();
  // messages: a surge of colour flowing along the curtains (its head as a share of each curtain)
  F.msg.fill(0);
  F.msgK.fill(0);
  // (a message for an app that is waiting flares its rays instead: readLamps)
  apps.messages.filter((m) => m.i >= 8).slice(-MAX_MSG).forEach((m, j) => {
    const age = clock() - m.t0;
    F.msg.set([m.colour[0], m.colour[1], m.colour[2], (age / MSG_RUN) * 1.3 - 0.15], j * 4);
    F.msgK[j] = apps.glow(m);
  });
  readLamps();
  F.lamp.fill(0);
  F.lampC.fill(0);
  lamps.forEach((l, j) => {
    F.lamp.set([l.s, l.lit, 0, 0], j * 4);
    F.lampC.set([l.col[0], l.col[1], l.col[2], 0], j * 4);
  });
}

// ---- one ray (the CPU's version of SPLAT_VS) ----
// R: the ray's light and colour this frame, filled by ray()
const R = { fx: 0, fz: 0, wgt: 0, Lr: 0, strong: 0, mk: 0, mc: [0, 0, 0], lin: 0, lc: [0, 0, 0] };
const F0 = [0, 0], F1 = [0, 0];
function ray(c, ci, n, ds) {
  const T = F.T, s = -c.span + n * ds;
  foot(c, s, T, F0);
  foot(c, s + ds, T, F1);
  const seg = Math.hypot(F1[0] - F0[0], F1[1] - F0[1]);
  R.fx = F0[0];
  R.fz = F0[1];
  // the rays: bright and dim side by side, drifting along, flickering
  const u = s - T * c.speed;
  const r = 0.55 * n1(u * 7 + ci * 17, 11) + 0.3 * n1(u * 23 + 5, 12) + 0.15 * n1(u * 61 - T * 0.6, 13);
  let I = 0.06 + 3.4 * Math.pow(r, 3.6);
  I *= 0.75 + 0.5 * n1(s * 37 + T * 2.3, 14 + ci);
  I *= 0.45 + 1.1 * Math.pow(n1(s * 0.55 - T * 0.09 + ci * 3, 15), 2); // brighter stretches flow along
  I *= smooth(c.span, c.span * 0.7, Math.abs(s)); // it fades out at both ends
  R.strong = I;
  R.Lr = rayHeight(c, ci, s, T);
  // messages: a surge flowing along, its colour left behind to fade
  const frac = (s + c.span) / (2 * c.span);
  R.mk = 0;
  for (let j = 0; j < MAX_MSG; j++) {
    const k = F.msgK[j];
    if (k <= 0) continue;
    const head = F.msg[j * 4 + 3], q = (frac - head) / 0.06;
    const g = Math.exp(-q * q) * smooth(1.4, 1.15, head) * Math.min(1, k * 2);
    const trail = frac < head ? 0.16 * k * Math.exp(-(head - frac) * 2) : 0;
    const m = Math.min(1, 0.7 * g + trail);
    if (m > R.mk) {
      R.mk = m;
      R.mc[0] = F.msg[j * 4];
      R.mc[1] = F.msg[j * 4 + 1];
      R.mc[2] = F.msg[j * 4 + 2];
    }
    I *= 1 + 1.1 * g;
  }
  // waiting apps: a few rays of the lamp curtain in their colour
  R.lin = 0;
  if (ci === LAMP_ON) {
    const w = (0.05 * c.z) / 2.5;
    for (let j = 0; j < MAX_LAMPS; j++) {
      const lit = F.lamp[j * 4 + 1];
      if (lit <= 0) continue;
      const k = smooth(w * 2, w * 0.5, Math.abs(s - F.lamp[j * 4])) * lit;
      if (k > R.lin) {
        R.lin = k;
        R.lc[0] = F.lampC[j * 4];
        R.lc[1] = F.lampC[j * 4 + 1];
        R.lc[2] = F.lampC[j * 4 + 2];
      }
    }
    if (R.lin > 0) I = Math.max(I, 0.5) * (1 + 2.2 * R.lin);
  }
  R.wgt = seg * I * c.gain * GAIN * dims.expo * (1 + 1.2 * F.flash);
  return R.wgt >= 1e-4;
}
// the colour at height h (a share of the ray's height): green low, magenta, violet at the top
const C3 = [0, 0, 0];
function colourAt(h, strong, mag) {
  const LO = SET.low, FO = SET.fold, HI = SET.high;
  const up = mag ? smooth(0.12, 0.6, h) : smooth(0.35, 0.95, h);
  const top = mag ? smooth(0.7, 1.3, h) : smooth(0.85, 1.5, h);
  const hem = NATURAL * (1 - smooth(0, 0.06, h)) * smooth(0.6, 1.4, strong) * 0.7;
  for (let k = 0; k < 3; k++) {
    let v = LO[k] + (FO[k] - LO[k]) * up;
    v += (HI[k] - v) * top;
    v += ([1, 0.35, 0.7][k] - v) * hem;
    C3[k] = v;
  }
  return C3;
}

// ---- the CPU renderer ----
function createCPU(canvas) {
  const ctx = canvas.getContext("2d", { alpha: false });
  if (!ctx) return null;
  const small = document.createElement("canvas"); // the wash: one pixel per cell, drawn stretched
  const sctx = small.getContext("2d");
  let img = null, Lr = null, Lg = null, Lb = null, tone = null, tmp = null, wash = null, kx = null, ky = null, lean = null;
  const styles = new Map();
  function style(r, g, b) {
    const key = (r << 16) | (g << 8) | b;
    let s = styles.get(key);
    if (!s) styles.set(key, (s = `rgb(${r},${g},${b})`));
    return s;
  }
  function add(px, py, r, g, b) {
    const { cw, ch, cols, rows } = dims;
    const x = px / cw - 0.5, y = py / ch - 0.5;
    const i = Math.floor(x), j = Math.floor(y);
    if (i < -1 || j < -1 || i >= cols || j >= rows) return;
    const fx = x - i, fy = y - j;
    for (let dj = 0; dj < 2; dj++) {
      const jj = j + dj;
      if (jj < 0 || jj >= rows) continue;
      const wy = dj ? fy : 1 - fy;
      for (let di = 0; di < 2; di++) {
        const ii = i + di;
        if (ii < 0 || ii >= cols) continue;
        const w = wy * (di ? fx : 1 - fx), k = jj * cols + ii;
        Lr[k] += r * w;
        Lg[k] += g * w;
        Lb[k] += b * w;
      }
    }
  }
  return {
    resize() {
      const { dpr, cols, rows, font } = dims, n = cols * rows;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.font = font;
      ctx.textBaseline = "top";
      small.width = cols;
      small.height = rows;
      img = sctx.createImageData(cols, rows);
      for (let i = 3; i < img.data.length; i += 4) img.data[i] = 255;
      Lr = new Float32Array(n);
      Lg = new Float32Array(n);
      Lb = new Float32Array(n);
      tone = new Float32Array(n * 4);
      tmp = new Float32Array(n * 3);
      wash = new Float32Array(n * 3);
      kx = blurKernel(BX, dims.ch * 0.9, dims.cw);
      ky = blurKernel(BY, dims.ch * 0.9, dims.ch);
      lean = new Uint8Array(n);
      for (let r = 0; r < rows; r++) for (let c = 0; c < cols; c++) lean[r * cols + c] = leanOf((c + 0.5) * dims.cw, (r + 0.5) * dims.ch);
    },
    draw() {
      const { cw, ch, cols, rows } = dims, n = cols * rows;
      Lr.fill(0);
      Lg.fill(0);
      Lb.fill(0);
      // 1. every point of every ray, added into the cells
      CURTAINS.forEach((c, ci) => {
        const N = samples(c), ds = (2 * c.span) / N;
        for (let i = 0; i <= N; i++) {
          if (!ray(c, ci, i, ds)) continue;
          const hmax = R.Lr * 1.6, dh = hmax / STEPS;
          for (let m = -2; m < STEPS; m++) {
            const h = (m + 0.5) * dh;
            if (!project(R.fx, 1 + h, R.fz)) continue;
            const prof = h < 0 ? Math.exp(h / (dh * 0.6)) * 0.4 : (1 - Math.exp(-h / (R.Lr * 0.04))) * Math.exp(-h / (R.Lr * 0.42));
            const col = colourAt(h / R.Lr, R.strong, c.mag);
            let r = col[0], g = col[1], b = col[2];
            if (R.mk > 0) {
              const k = R.mk * (0.6 + 0.4 * (1 - h / hmax));
              r += (R.mc[0] - r) * k;
              g += (R.mc[1] - g) * k;
              b += (R.mc[2] - b) * k;
            }
            if (R.lin > 0) {
              const k = Math.min(1, R.lin);
              r += (R.lc[0] - r) * k;
              g += (R.lc[1] - g) * k;
              b += (R.lc[2] - b) * k;
            }
            const v = R.wgt * prof * dh;
            add(P[0], P[1], r * v, g * v, b * v);
          }
        }
      });
      // 2. tone map, and the wash: the same light blurred
      for (let i = 0; i < n; i++) {
        const r = 1 - Math.exp(-Lr[i] * 0.9), g = 1 - Math.exp(-Lg[i] * 0.9), b = 1 - Math.exp(-Lb[i] * 0.9);
        tone[i * 4] = r;
        tone[i * 4 + 1] = g;
        tone[i * 4 + 2] = b;
        tone[i * 4 + 3] = 0.3 * r + 0.55 * g + 0.15 * b;
      }
      for (let r = 0; r < rows; r++)
        for (let c = 0; c < cols; c++) {
          let a = 0, b = 0, d = 0;
          for (let k = -BX; k <= BX; k++) {
            const cc = c + k;
            if (cc < 0 || cc >= cols) continue;
            const w = kx[k + BX], j = (r * cols + cc) * 4;
            a += tone[j] * w;
            b += tone[j + 1] * w;
            d += tone[j + 2] * w;
          }
          const o = (r * cols + c) * 3;
          tmp[o] = a;
          tmp[o + 1] = b;
          tmp[o + 2] = d;
        }
      for (let r = 0; r < rows; r++)
        for (let c = 0; c < cols; c++) {
          let a = 0, b = 0, d = 0;
          for (let k = -BY; k <= BY; k++) {
            const rr = r + k;
            if (rr < 0 || rr >= rows) continue;
            const w = ky[k + BY], j = (rr * cols + c) * 3;
            a += tmp[j] * w;
            b += tmp[j + 1] * w;
            d += tmp[j + 2] * w;
          }
          const i = r * cols + c;
          img.data[i * 4] = Math.min(255, a * WASH * 255);
          img.data[i * 4 + 1] = Math.min(255, b * WASH * 255);
          img.data[i * 4 + 2] = Math.min(255, d * WASH * 255);
        }
      sctx.putImageData(img, 0, 0);
      ctx.globalCompositeOperation = "source-over";
      ctx.globalAlpha = 1;
      ctx.imageSmoothingEnabled = true;
      ctx.imageSmoothingQuality = "low"; // plain blending between cells, like the GPU's
      ctx.drawImage(small, 0, 0, cols * cw, rows * ch);
      // 3. characters (and stars where it's dark), added on top
      ctx.globalCompositeOperation = "lighter";
      const groups = new Map();
      const q6 = (v) => Math.max(0, Math.min(255, Math.round((v * 255) / 6) * 6));
      for (let r = 0; r < rows; r++)
        for (let c = 0; c < cols; c++) {
          const i = r * cols + c, L = tone[i * 4 + 3];
          let chr, cr, cg, cb;
          if (L >= MIN_LUM) {
            const lvl = Math.min(4, Math.floor(Math.pow((L - MIN_LUM) / 0.6, 0.8) * 5));
            chr = GLYPHS[RAMPS[lean[i]][lvl]];
            const k = 1.25 + 0.6 * L;
            cr = tone[i * 4] * k;
            cg = tone[i * 4 + 1] * k;
            cb = tone[i * 4 + 2] * k;
          } else {
            const st = starAt(c, r, L, F.t);
            if (!st) continue;
            chr = st.big ? "+" : ".";
            cr = STAR_RGB[0] * st.a;
            cg = STAR_RGB[1] * st.a;
            cb = STAR_RGB[2] * st.a;
          }
          const sty = style(q6(cr), q6(cg), q6(cb));
          let list = groups.get(sty);
          if (!list) groups.set(sty, (list = []));
          list.push(c, r, chr);
        }
      for (const [sty, list] of groups) {
        ctx.fillStyle = sty;
        for (let i = 0; i < list.length; i += 3) ctx.fillText(list[i + 2], list[i] * cw, list[i + 1] * ch);
      }
      ctx.globalCompositeOperation = "source-over";
    },
  };
}
// a gaussian over cells `reach` each way, sigma in px, cells `step` px apart
function blurKernel(reach, sigma, step) {
  const k = [];
  let sum = 0;
  for (let i = -reach; i <= reach; i++) {
    const v = Math.exp(-((i * step) ** 2) / (2 * sigma * sigma));
    k.push(v);
    sum += v;
  }
  return k.map((v) => v / sum);
}
// which way the ray through a point leans (towards the point overhead): RAMPS index
function leanOf(x, y) {
  const vx = dims.W / 2, vy = dims.H / 2 - (CP / SP) * dims.Fp;
  let a = (Math.atan2(-(vy - y), vx - x) * 180) / Math.PI;
  a = ((a % 180) + 180) % 180;
  return a > 70 && a < 110 ? 0 : a >= 20 && a <= 70 ? 1 : a >= 110 && a <= 160 ? 2 : 3;
}
// a star in cell (c, r) where the light is under MIN_LUM: { a, big } or null
function starAt(c, r, L, t) {
  if (L > 0.06 || hash(c, r, 41) >= STAR_RATE) return null;
  const m = hash(c, r, 42), ph = hash(c, r, 43) * 6.2832;
  const tw = 0.55 + 0.45 * Math.sin(t * (0.6 + m) + ph);
  const a = (0.15 + 0.45 * m * m) * tw * (1 - L / 0.06);
  return a > 0.02 ? { a, big: m > 0.93 } : null;
}

// ---- the GPU renderer ----
const f1 = (v) => (Number.isInteger(v) ? `${v}.0` : `${+v.toFixed(6)}`);
const v3 = (a) => `vec3(${a.map(f1).join(", ")})`;
const NOISE_GLSL = `
// common.js hash(x, y, z): the same 32-bit integer maths
float hash3(int x, int y, int z) {
  uint h = uint(x) * 374761393u + uint(y) * 668265263u + uint(z) * 2147483647u;
  h = (h ^ (h >> 13u)) * 1274126177u;
  h = h ^ (h >> 16u);
  return float(h) / 4294967296.0;
}
float n1(float x, int seed) {
  float i = floor(x), f = x - i;
  f = f * f * (3.0 - 2.0 * f);
  float a = hash3(int(i), seed, 77);
  return a + (hash3(int(i) + 1, seed, 77) - a) * f;
}`;
// one point of one ray per vertex: n = which ray along the curtain, m = which step up it
const SPLAT_VS = `#version 300 es
precision highp float;
precision highp int;
uniform vec4 uC0, uC1, uC2, uC3; // the curtain: (z, yaw, span, ds) (a1, k1, w1, a2) (k2, w2, L, gain) (speed, mag, index, -)
uniform float uT, uFlash, uExpo, uFp;
uniform vec2 uRes, uCell, uGrid;
uniform vec4 uMsg[${MAX_MSG}];
uniform float uMsgK[${MAX_MSG}];
uniform vec4 uLamp[${MAX_LAMPS}];
uniform vec4 uLampC[${MAX_LAMPS}];
flat out vec2 vC;
flat out vec3 vCol;
${NOISE_GLSL}
vec2 foot(float s) {
  float cy = cos(uC0.y), sy = sin(uC0.y);
  float off = uC1.x * sin(uC1.y * s + uC1.z * uT * 6.2832) + uC1.w * sin(uC2.x * s + uC2.y * uT * 6.2832 + 1.3);
  return vec2(s * cy - sy * off, uC0.x + s * sy + cy * off);
}
float sm(float a, float b, float v) { float t = clamp((v - a) / (b - a), 0.0, 1.0); return t * t * (3.0 - 2.0 * t); }
void away() { gl_Position = vec4(2.0, 2.0, 2.0, 1.0); gl_PointSize = 0.0; vC = vec2(0.0); vCol = vec3(0.0); }
void main() {
  int per = ${STEPS + 2}, n = gl_VertexID / per, m = gl_VertexID - n * per - 2;
  int ci = int(uC3.z);
  float span = uC0.z, ds = uC0.w, s = -span + float(n) * ds, T = uT;
  vec2 f = foot(s), f2 = foot(s + ds);
  float seg = length(f2 - f);
  float u = s - T * uC3.x;
  float r = 0.55 * n1(u * 7.0 + float(ci) * 17.0, 11) + 0.3 * n1(u * 23.0 + 5.0, 12) + 0.15 * n1(u * 61.0 - T * 0.6, 13);
  float I = 0.06 + 3.4 * pow(r, 3.6);
  I *= 0.75 + 0.5 * n1(s * 37.0 + T * 2.3, 14 + ci);
  I *= 0.45 + 1.1 * pow(n1(s * 0.55 - T * 0.09 + float(ci) * 3.0, 15), 2.0);
  I *= sm(span, span * 0.7, abs(s));
  float strong = I;
  float Lr = uC2.z * (0.55 + 0.7 * n1(u * 3.0 + 40.0, 16 + ci));
  float frac = (s + span) / (2.0 * span);
  float mk = 0.0;
  vec3 mc = vec3(0.0);
  for (int j = 0; j < ${MAX_MSG}; j++) {
    float k = uMsgK[j];
    if (k <= 0.0) continue;
    float head = uMsg[j].w, q = (frac - head) / 0.06;
    float g = exp(-q * q) * sm(1.4, 1.15, head) * min(1.0, k * 2.0);
    float trail = frac < head ? 0.16 * k * exp(-(head - frac) * 2.0) : 0.0;
    float mm = min(1.0, 0.7 * g + trail);
    if (mm > mk) { mk = mm; mc = uMsg[j].rgb; }
    I *= 1.0 + 1.1 * g;
  }
  float lin = 0.0;
  vec3 lc = vec3(0.0);
  if (ci == ${LAMP_ON}) {
    float w = 0.05 * uC0.x / 2.5;
    for (int j = 0; j < ${MAX_LAMPS}; j++) {
      float lit = uLamp[j].y;
      if (lit <= 0.0) continue;
      float k = sm(w * 2.0, w * 0.5, abs(s - uLamp[j].x)) * lit;
      if (k > lin) { lin = k; lc = uLampC[j].rgb; }
    }
    if (lin > 0.0) I = max(I, 0.5) * (1.0 + 2.2 * lin);
  }
  float wgt = seg * I * uC2.w * ${f1(GAIN)} * uExpo * (1.0 + 1.2 * uFlash);
  if (wgt < 1e-4) { away(); return; }
  float hmax = Lr * 1.6, dh = hmax / ${STEPS}.0, h = (float(m) + 0.5) * dh;
  vec3 p = vec3(f.x, 1.0 + h, f.y);
  float cy = p.y * ${f1(CP)} - p.z * ${f1(SP)}, cz = p.y * ${f1(SP)} + p.z * ${f1(CP)};
  if (cz < 0.05) { away(); return; }
  vec2 px = vec2(uRes.x * 0.5 + p.x / cz * uFp, uRes.y * 0.5 - cy / cz * uFp);
  float prof = h < 0.0 ? exp(h / (dh * 0.6)) * 0.4 : (1.0 - exp(-h / (Lr * 0.04))) * exp(-h / (Lr * 0.42));
  // the colour: green low, magenta higher, violet at the top, a pink lower edge
  float hh = h / Lr, mag = uC3.y;
  float up = mag > 0.5 ? sm(0.12, 0.6, hh) : sm(0.35, 0.95, hh);
  float top = mag > 0.5 ? sm(0.7, 1.3, hh) : sm(0.85, 1.5, hh);
  float hem = ${f1(NATURAL)} * (1.0 - sm(0.0, 0.06, hh)) * sm(0.6, 1.4, strong) * 0.7;
  vec3 col = mix(${v3(SET.low)}, ${v3(SET.fold)}, up);
  col = mix(col, ${v3(SET.high)}, top);
  col = mix(col, vec3(1.0, 0.35, 0.7), hem);
  if (mk > 0.0) col = mix(col, mc, mk * (0.6 + 0.4 * (1.0 - h / hmax)));
  if (lin > 0.0) col = mix(col, lc, min(1.0, lin));
  vec2 X = px / uCell; // in cells
  vC = X;
  vCol = col * (wgt * prof * dh);
  gl_Position = vec4(X / uGrid * 2.0 - 1.0, 0.0, 1.0);
  gl_PointSize = 2.0;
}`;
// each point spreads over the four nearest cells like the CPU's add()
const SPLAT_FS = `#version 300 es
precision highp float;
flat in vec2 vC;
flat in vec3 vCol;
out vec4 o;
void main() {
  vec2 d = abs(gl_FragCoord.xy - vC);
  o = vec4(vCol * max(0.0, 1.0 - d.x) * max(0.0, 1.0 - d.y), 1.0);
}`;
// per cell: the light tone-mapped (o0: colour, brightness) and the wash (o1: the same blurred)
const kxGLSL = (cw, ch) => blurKernel(BX, ch * 0.9, cw);
const TONE_FS = `#version 300 es
precision highp float;
uniform sampler2D uRaw;
uniform float uKx[${2 * BX + 1}], uKy[${2 * BY + 1}];
layout(location = 0) out vec4 o0;
layout(location = 1) out vec4 o1;
vec3 tone(ivec2 c) { return 1.0 - exp(-texelFetch(uRaw, c, 0).rgb * 0.9); }
void main() {
  ivec2 c = ivec2(gl_FragCoord.xy), size = textureSize(uRaw, 0);
  vec3 t = tone(c);
  o0 = vec4(t, 0.3 * t.r + 0.55 * t.g + 0.15 * t.b);
  vec3 w = vec3(0.0);
  for (int dy = -${BY}; dy <= ${BY}; dy++)
    for (int dx = -${BX}; dx <= ${BX}; dx++) {
      ivec2 n = c + ivec2(dx, dy);
      if (n.x < 0 || n.y < 0 || n.x >= size.x || n.y >= size.y) continue;
      w += tone(n) * (uKx[dx + ${BX}] * uKy[dy + ${BY}]);
    }
  o1 = vec4(w * ${f1(WASH)}, 1.0);
}`;
const SCREEN_FS = `#version 300 es
precision highp float;
uniform sampler2D uTone, uWash;
uniform vec2 uCell, uRes;
uniform float uDpr, uCanvasH, uT, uFp;
out vec4 o;
${GLYPH_GLSL}
${NOISE_GLSL}
int leanOf(vec2 p) {
  vec2 v = vec2(uRes.x * 0.5, uRes.y * 0.5 - ${f1(CP / SP)} * uFp);
  float a = degrees(atan(-(v.y - p.y), v.x - p.x));
  a = mod(mod(a, 180.0) + 180.0, 180.0);
  return a > 70.0 && a < 110.0 ? 0 : a >= 20.0 && a <= 70.0 ? 1 : a >= 110.0 && a <= 160.0 ? 2 : 3;
}
void main() {
  vec2 css = vec2(gl_FragCoord.x, uCanvasH - gl_FragCoord.y) / uDpr;
  ivec2 size = textureSize(uTone, 0);
  ivec2 c = clamp(ivec2(floor(css / uCell)), ivec2(0), size - 1);
  vec3 col = texture(uWash, css / (uCell * vec2(size))).rgb;
  vec4 t = texelFetch(uTone, c, 0);
  float L = t.a, slot = -1.0;
  vec3 ink;
  if (L >= ${f1(MIN_LUM)}) {
    int lvl = min(4, int(floor(pow((L - ${f1(MIN_LUM)}) / 0.6, 0.8) * 5.0)));
    int lean = leanOf((vec2(c) + 0.5) * uCell);
    ${RAMPS.map((ramp, k) => `if (lean == ${k}) slot = ${ramp.map((g, i) => `lvl == ${i} ? ${f1(g)} : `).join("")}0.0;`).join("\n    ")}
    ink = t.rgb * (1.25 + 0.6 * L);
  } else if (L <= 0.06 && hash3(c.x, c.y, 41) < ${f1(STAR_RATE)}) {
    float m = hash3(c.x, c.y, 42), ph = hash3(c.x, c.y, 43) * 6.2832;
    float a = (0.15 + 0.45 * m * m) * (0.55 + 0.45 * sin(uT * (0.6 + m) + ph)) * (1.0 - L / 0.06);
    if (a > 0.02) {
      slot = m > 0.93 ? ${f1(GLYPHS.indexOf("+"))} : 0.0;
      ink = ${v3(STAR_RGB)} * a;
    }
  }
  if (slot >= 0.0) {
    vec3 q = clamp(floor(ink * 255.0 / 6.0 + 0.5) * 6.0, 0.0, 255.0); // colours in steps of 6, like the CPU's
    col += q / 255.0 * glyphInk(slot, q, (css - vec2(c) * uCell) * uDpr);
  }
  o = vec4(col, 1.0);
}`;

function createGL(canvas) {
  const gl = gpuContext(canvas, STILL);
  if (!gl) return null;
  // 32-bit float light adds up tiny amounts exactly; half floats as a fallback
  const full = !!gl.getExtension("EXT_float_blend") && !!gl.getExtension("EXT_color_buffer_float");
  let splat, toneP, screen;
  try {
    splat = compile(gl, SPLAT_VS, SPLAT_FS);
    toneP = compile(gl, QUAD_VS, TONE_FS);
    screen = compile(gl, QUAD_VS, SCREEN_FS);
  } catch (e) {
    console.warn("afterglow: GPU aurora unavailable, using the CPU:", e.message);
    return null;
  }
  const vao = gl.createVertexArray();
  const atlas = gl.createTexture();
  let g = null;
  return {
    resize() {
      const { dpr, cw, ch, cols, rows, fontPx, font } = dims;
      if (g) [g.raw, g.tone, g.wash].forEach((t) => gl.deleteTexture(t)), gl.deleteFramebuffer(g.fRaw), gl.deleteFramebuffer(g.fTone);
      const raw = floatTex(gl, cols, rows, full), tone = floatTex(gl, cols, rows), wash = floatTex(gl, cols, rows);
      gl.bindTexture(gl.TEXTURE_2D, wash);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      const fRaw = gl.createFramebuffer();
      gl.bindFramebuffer(gl.FRAMEBUFFER, fRaw);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, raw, 0);
      const fTone = gl.createFramebuffer();
      gl.bindFramebuffer(gl.FRAMEBUFFER, fTone);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tone, 0);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT1, gl.TEXTURE_2D, wash, 0);
      gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      g = { raw, tone, wash, fRaw, fTone, kx: new Float32Array(kxGLSL(cw, ch)), ky: new Float32Array(blurKernel(BY, ch * 0.9, ch)), ...buildAtlas(gl, atlas, GLYPHS, { cw, ch, dpr, fontPx, font }) };
    },
    draw() {
      if (!g) return;
      const { W, H, dpr, cw, ch, cols, rows } = dims;
      gl.bindVertexArray(vao);
      for (let i = 0; i < 4; i++) {
        gl.activeTexture(gl.TEXTURE0 + i);
        gl.bindTexture(gl.TEXTURE_2D, null);
      }
      // 1. every point of every ray, added into the cells
      gl.bindFramebuffer(gl.FRAMEBUFFER, g.fRaw);
      gl.viewport(0, 0, cols, rows);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
      gl.useProgram(splat.p);
      const u = splat.u;
      gl.uniform1f(u.uT, F.T);
      gl.uniform1f(u.uFlash, F.flash);
      gl.uniform1f(u.uExpo, dims.expo);
      gl.uniform1f(u.uFp, dims.Fp);
      gl.uniform2f(u.uRes, W, H);
      gl.uniform2f(u.uCell, cw, ch);
      gl.uniform2f(u.uGrid, cols, rows);
      if (u["uMsg[0]"]) gl.uniform4fv(u["uMsg[0]"], F.msg);
      if (u["uMsgK[0]"]) gl.uniform1fv(u["uMsgK[0]"], F.msgK);
      if (u["uLamp[0]"]) gl.uniform4fv(u["uLamp[0]"], F.lamp);
      if (u["uLampC[0]"]) gl.uniform4fv(u["uLampC[0]"], F.lampC);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.ONE, gl.ONE);
      CURTAINS.forEach((c, ci) => {
        const N = samples(c);
        gl.uniform4f(u.uC0, c.z, c.yaw, c.span, (2 * c.span) / N);
        gl.uniform4f(u.uC1, c.a1, c.k1, c.w1, c.a2);
        gl.uniform4f(u.uC2, c.k2, c.w2, c.L, c.gain);
        gl.uniform4f(u.uC3, c.speed, c.mag, ci, 0);
        gl.drawArrays(gl.POINTS, 0, (N + 1) * (STEPS + 2));
      });
      gl.disable(gl.BLEND);
      // 2. tone map and the wash
      gl.bindFramebuffer(gl.FRAMEBUFFER, g.fTone);
      gl.useProgram(toneP.p);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, g.raw);
      gl.uniform1i(toneP.u.uRaw, 0);
      gl.uniform1fv(toneP.u["uKx[0]"], g.kx);
      gl.uniform1fv(toneP.u["uKy[0]"], g.ky);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      // 3. characters and wash to the screen
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.useProgram(screen.p);
      const s = screen.u;
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, g.tone);
      gl.uniform1i(s.uTone, 0);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, g.wash);
      gl.uniform1i(s.uWash, 1);
      gl.activeTexture(gl.TEXTURE2);
      gl.bindTexture(gl.TEXTURE_2D, atlas);
      gl.uniform1i(s.uAtlas, 2);
      gl.uniform1f(s.uAtlasW, g.slotW);
      gl.uniform1f(s.uAtlasH, g.slotH);
      gl.uniform2f(s.uCell, cw, ch);
      gl.uniform2f(s.uRes, W, H);
      gl.uniform1f(s.uDpr, dpr);
      gl.uniform1f(s.uCanvasH, canvas.height);
      gl.uniform1f(s.uT, F.t);
      gl.uniform1f(s.uFp, dims.Fp);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
  };
}

// ---- the page ----
const LABEL = "The northern lights overhead: curtains of green, magenta and violet rays folding across the sky, drawn in glowing characters.";
function newCanvas() {
  const c = document.createElement("canvas");
  c.className = "canvas-wall";
  c.setAttribute("role", "img");
  c.setAttribute("aria-label", LABEL);
  return c;
}
let canvas = newCanvas();
document.body.appendChild(canvas);
document.body.style.background = `rgb(${cssRGB("--bg").join(",")})`;
let Rn = wantGPU() ? createGL(canvas) : null;
function useCPU() {
  // a canvas that was (or was tried as) WebGL stays WebGL: start a fresh one
  const fresh = newCanvas();
  canvas.replaceWith(fresh);
  canvas = fresh;
  Rn = createCPU(canvas);
  document.documentElement.dataset.renderer = "cpu";
}
if (Rn) {
  document.documentElement.dataset.renderer = "gpu";
  canvas.addEventListener("webglcontextlost", (e) => {
    e.preventDefault();
    console.warn("afterglow: GPU context lost, switching aurora to the CPU");
    useCPU();
    resize();
    render(performance.now());
  });
} else useCPU();

const measure = document.createElement("canvas").getContext("2d"); // for character widths
function resize() {
  const dpr = STILL ? 1 : devicePixelRatio || 1; // stills are exactly the size asked for
  const W = innerWidth, H = innerHeight;
  canvas.width = Math.round(W * dpr);
  canvas.height = Math.round(H * dpr);
  // big characters: the rays read best at about 60 rows
  const fontPx = Math.max(8, Math.min(22, H / 70));
  const font = `400 ${fontPx}px "JetBrains Mono", ui-monospace, Menlo, Consolas, monospace`;
  measure.font = font;
  const cw = wholePx(measure.measureText("M").width, dpr), ch = wholePx(fontPx * 1.17, dpr);
  const cols = Math.ceil(W / cw), rows = Math.ceil(H / ch);
  // expo: the same light per cell whatever the screen and cell size (the light that
  // lands in a cell grows with its area and shrinks with the screen's)
  dims = { W, H, dpr, cw, ch, cols, rows, fontPx, font, Fp: H / 2 / Math.tan(FOV / 2), expo: (0.1054 * H * H) / (cw * ch), dens: Math.max(1, cols / 190) };
  placeSpots();
  Rn.resize();
}

const start = performance.now();
let lastMs = 0;
let frozen = null; // ?debug: __auroraStep(t) holds the picture at t
function render(now) {
  setFrame(frozen != null ? frozen : STILL ? STILL_AT : reduced ? 20 : (now - start) / 1000 + num("at", 20, 0, 1e6));
  const t0 = performance.now();
  Rn.draw();
  lastMs = performance.now() - t0;
}

if (params.has("debug")) {
  // counts and the time the last frame took here (on the GPU: only the calls, not the drawing)
  window.__aurora = () => ({ renderer: document.documentElement.dataset.renderer, cells: dims.cols * dims.rows, frameMs: +lastMs.toFixed(2), lamps: lamps.map((l) => ({ source: l.source, foot: l.a.map(Math.round), top: l.b.map(Math.round), lit: +l.lit.toFixed(2) })) });
  window.__auroraStep = (t) => ((frozen = t), setFrame(t), Rn.draw()); // null: run again
}

if (STILL) {
  // one frame at the chosen moment, handed to the stills page
  fontReady().then(() => {
    resize();
    render(0);
    sendStill(canvas);
  });
} else {
  resize();
  addEventListener("resize", () => {
    resize();
    render(performance.now());
  });
  document.fonts?.ready.then(() => {
    resize();
    render(performance.now());
  });
  // ?fps lowers the rate (Settings → performance), never raises it. The CPU
  // version adds up every ray point in JS, so it runs slower
  const rate = document.documentElement.dataset.renderer === "gpu" ? 20 : 8;
  paceFrames(reduced ? 1 : preview ? 8 : Math.min(rate, num("fps", rate, 6, 60)), render);
}
