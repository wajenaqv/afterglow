// Pond: rain on still water under an overcast sky, seen from 45 degrees above.
//
// Shimmer's water and renderer (shimmer.js), calmed to a pond, with a different
// light. There is no sun here. Water mirrors the sky weakly where you look down
// into it and strongly at a glancing angle (Fresnel), so the far water is pale
// and the near water dark. Each raindrop sends out a short train of ripples; a
// ring shows because its far side leans away from you (more sky) and its near
// side towards you (less). The wash behind the characters carries that light
// smoothly. Characters are drawn only where a ring lifts the light above what
// still water would show there, and the steepest fresh crests carry a small
// spark. A drop lands with one spark (a second "rebound" spark with its own
// ripples was tried: too busy, owner).
//
// Cheap on purpose, like shimmer: all the maths runs once per character cell,
// never per pixel. The screen pass only reads those cells: the cell's character,
// a soft wash of colour behind it, and the bloom of the points round it.
//
// One piece of maths, twice: `compute` (JS, the CPU renderer) and LIGHT_FS (GLSL,
// the GPU renderer) are the same, line for line. Keep them in step, and compare
// ?render=cpu with ?render=gpu after any change (tools/compare.html). Rain is a
// formula of time (drop n lands at a hashed moment and place), so both renderers,
// stills and reduced motion all show the same rings.
//
// Reactions (signals.rs): a message is one bigger drop, its spark and the light
// on its rings in the app's colour. A waiting app is shimmer's floating light for
// now: a glowing point in its colour riding the water with a short streak towards
// you; rest the cursor on it for 0.8 s and it's seen. A message for an app whose
// light is already there flares that light. A flash brightens the rings.
//
// Options: ?tint=natural|warm|cool|grey|green  ?water=black (no colour in the
// water, light only)  ?rain=1.5|3|4 (drops a second)  ?debug (window.__pond())

import { params, num, hash, cssRGB, STILL, STILL_AT, HOVER, pointer, seenLantern, fontReady, sendStill, paceFrames, wholePx } from "./common.js";
import { SHIMMER } from "./palettes.js";
import { wantGPU } from "./gpu.js";
import { GLYPH_GLSL, QUAD_VS, buildAtlas, compile, floatTex, gpuContext } from "./glyph-atlas.js";
import { trackApps, now as clock } from "./waiting.js";

const reduced = !STILL && matchMedia("(prefers-reduced-motion: reduce)").matches;
const preview = params.has("preview");
const TAU = Math.PI * 2;

const SET = SHIMMER[params.get("tint")] ?? SHIMMER.natural;
const WATER_ON = params.get("water") === "black" ? 0 : 1;

// ---- the water: shimmer's waves, about a third as steep ----
const NW = 12, NSWELL = 5;
const LAM = [9.0, 5.9, 3.3, 2.1, 1.27, 0.83, 0.61, 0.47, 0.36, 0.29, 0.23, 0.18]; // wavelengths
const TH = [-0.15, 0.25, -0.42, 0.1, 0.5, 0.9, -1.3, 2.4, -0.4, 1.9, -2.6, 0.3]; // directions
const ST = [0.1, 0.1, 0.09, 0.08, 0.07, 0.075, 0.075, 0.07, 0.07, 0.065, 0.065, 0.06].map((v) => v * 0.35); // steepness
const K = LAM.map((l) => TAU / l);
const DX = TH.map((a) => Math.sin(a)), DY = TH.map((a) => -Math.cos(a));
const OM = K.map((k, i) => Math.sqrt(9.8 * k) * (i < NSWELL ? 0.45 : 0.3)); // slowed: calm water
const PX = LAM.map((_, i) => Math.cos(i * 2.4)), PY = LAM.map((_, i) => Math.sin(i * 2.4)); // the ripples' patches
const CAMH = 6; // the eye's height over the water
const FOV = 0.808; // 2 tan(22 degrees)
const RAMP = ".:;+*#@"; // no - or =: rows of them read as scanlines
const EDGES = [0.07, 0.2, 0.38, 0.6, 0.95, 1.6, 2.3]; // light -> which of RAMP
const POINT = 2.4; // how much a point of light adds to its cell's light
const REACH_X = 3, REACH_Y = 2; // cells a point's bloom reaches, each way
const MAX_LAMPS = 8;
// where the floating lights sit, as shares of the screen: clear of the left fifth
const SPOTS = [[0.36, 0.66], [0.8, 0.7], [0.56, 0.82], [0.26, 0.5], [0.9, 0.52], [0.68, 0.8], [0.44, 0.48], [0.72, 0.56]];
const STREAK = 1.6; // how far a light's reflection runs towards you, in water units

// ---- the light ----
const F0 = 0.03; // how much sky the water mirrors looking straight down into it
// (the true curve rises with the 5th power of the angle; the 3rd is used, or
// the rings barely show from this high up)
const SKY = 4; // the sky's brightness
const LIFT = 1.2; // a cell gets a character when its light is this many times still water's
const GAIN = 2.4; // ...and this much character light per unit above that

// ---- rain ----
// (Tried and dropped, owner 2026-12-02: a harder hit with many small short rings, and a drizzle of
// pinpricks between the rings. The slow wide rings as they are were preferred.)
const RAIN = num("rain", 3, 0, 4); // drops a second
const LIFE = 6; // seconds a ring lasts
const MAX_DROPS = 28; // LIFE * 4 a second, and a few messages
const RING_L = 0.62, RING_K = TAU / RING_L; // a ring's ripple length
const HIT = 0.24; // seconds the landing's spark lasts

const smooth = (a, b, v) => {
  const t = Math.min(1, Math.max(0, (v - a) / (b - a)));
  return t * t * (3 - 2 * t);
};
const clamp01 = (v) => Math.min(1, Math.max(0, v));
// the overcast sky's soft brighter patches, by where a mirrored ray points
const cloud = (x, y, t) => 0.6 + 0.4 * Math.sin(x * 1.3 + 0.8 * Math.sin(y * 0.9 + t * 0.01)) * Math.sin(y * 1.1 + 1.0);

// ---- reactions ----
const leaving = []; // lights going out: { i, colour, t0 }
const apps = trackApps({ keep: 4, onSeen: (a) => leaving.push({ i: a.i, colour: a.base, t0: clock() }) });

// A point on the screen (CSS px) -> the water under it, and back
function toWater(X, Y) {
  const { W, H } = dims, px = (X - 0.5 * W) / H, py = -(Y - 0.5 * H) / H;
  const tH = CAMH / (0.7071 - py * FOV * 0.7071);
  return [px * FOV * tH, (0.7071 + py * FOV * 0.7071) * tH];
}
function toScreen(x, z) {
  const { W, H } = dims, a = (0.7071 * (z - CAMH)) / (z + CAMH);
  return [((x * (0.7071 + a)) / (z * FOV)) * H + 0.5 * W, 0.5 * H - (a / (FOV * 0.7071)) * H];
}

// The drops whose rings are on the water now:
// { x, z (on the water), sx, sy (CSS px), age, amp, R, wd, k, col, msg }
const drops = [];
function addDrop(X, Y, age, amp, col, msg) {
  if (age < 0 || age > LIFE || drops.length >= MAX_DROPS) return;
  const [x, z] = toWater(X, Y), R = 1.15 * age;
  // k: how strong the ring is now (it fades as it widens)
  drops.push({ x, z, sx: X, sy: Y, age, amp, R, wd: 0.34 + 0.2 * age, k: (amp * Math.exp(-age / 2.3) * smooth(0, 0.2, age)) / Math.sqrt(0.5 + R), col, msg });
}
function readDrops(t) {
  apps.tidy();
  drops.length = 0;
  if (!dims) return;
  const { W, H } = dims;
  // a message: one bigger drop in its colour (a message for an app whose light
  // is on the water flares that light instead: readLamps)
  for (const m of apps.messages) {
    if (m.i < 8) continue;
    const n = Math.floor(m.t0 * 1000) % 100000;
    addDrop((0.3 + 0.5 * hash(n, 1, 11)) * W, (0.35 + 0.4 * hash(n, 2, 11)) * H, clock() - m.t0, 2.0, m.colour, 1);
  }
  // rain: drop n lands at a moment and a place hashed from n
  if (RAIN <= 0) return;
  for (let n = Math.floor((t - LIFE) * RAIN) - 1; n <= t * RAIN; n++) {
    const at = (n + hash(n, 1, 7)) / RAIN;
    addDrop(hash(n, 2, 7) * W, (0.02 + 0.98 * hash(n, 3, 7)) * H, t - at, 0.5 + 0.65 * hash(n, 4, 7), SET.glint, 0);
  }
}

// the floating lights now: { source, col, lit, wx, wy (on the water), sx, sy (CSS px) }
const lamps = [];
let over = null; // the light under the cursor: { source, at }
function readLamps(t) {
  lamps.length = 0;
  if (!dims) return;
  const { H, ch } = dims, tm = clock();
  const place = (i) => {
    const k = ((i % MAX_LAMPS) + MAX_LAMPS) % MAX_LAMPS, sp = SPOTS[k];
    const [bx, by] = toWater(sp[0] * dims.W, sp[1] * H);
    // it drifts a little, and bobs
    const wx = bx + (reduced ? 0 : 0.16 * Math.sin(t * 0.11 + k * 2.1)), wy = by + (reduced ? 0 : 0.14 * Math.sin(t * 0.09 + k * 1.3));
    const [sx, sy] = toScreen(wx, wy);
    return { wx, wy, sx, sy: sy + (reduced ? 0 : 0.3 * ch * Math.sin(t * 0.7 + k * 1.9)) };
  };
  for (const a of apps.waiting) {
    if (lamps.length >= MAX_LAMPS) break;
    let lit = apps.lit(a);
    // a message for this app: its light flares, and fades over the afterglow
    for (const m of apps.messages) if (m.source === a.source && m.i < 8) lit *= 1 + 0.6 * apps.glow(m);
    // the cursor resting on it drains it
    if (over?.source === a.source) lit *= 1 - 0.5 * Math.min(1, (performance.now() - over.at) / 800);
    lamps.push({ source: a.source, col: a.colour, lit, ...place(a.i) });
  }
  for (let k = leaving.length - 1; k >= 0; k--) {
    const l = leaving[k], age = tm - l.t0;
    if (age > 1.2) leaving.splice(k, 1);
    else if (lamps.length < MAX_LAMPS) lamps.push({ source: null, col: l.colour, lit: 0.5 * (1 - age / 1.2) ** 2, ...place(l.i) });
  }
  // seen: the cursor rested 0.8 s on a light or on its reflection
  if (!HOVER || !pointer.on) return void (over = null);
  const hit = lamps.find((l) => {
    if (!l.source) return false;
    const dx = pointer.x - l.sx, dy = pointer.y - l.sy;
    return Math.hypot(dx, dy) < 0.045 * H || (Math.abs(dx) < 0.04 * H && dy > 0 && dy < 0.15 * H);
  });
  if (!hit) over = null;
  else if (over?.source !== hit.source) over = { source: hit.source, at: performance.now() };
  else if (performance.now() - over.at > 800) {
    seenLantern(hit.source);
    over = null;
  }
}

// ---- the frame's numbers, shared by both renderers ----
const F = { t: 20, ph: new Float32Array(NW), flash: 0 };
function setFrame(t) {
  F.t = t;
  // each wave's phase, wrapped here in double precision: the GPU's floats would
  // lose it after an hour of running
  for (let i = 0; i < NW; i++) F.ph[i] = (OM[i] * t) % TAU;
  F.flash = apps.flash();
  if (F.flash < 0.004) F.flash = 0;
  readDrops(t);
  readLamps(t);
}

// ---- the CPU renderer's cells ----
let dims = null; // { W, H, dpr, cw, ch, cols, rows, fontPx, font }
let cells = null;
function layoutCells() {
  const { W, H, cw, ch, cols, rows } = dims, n = cols * rows;
  cells = {
    wx: new Float32Array(n), wy: new Float32Array(n), dx: new Float32Array(n), dy: new Float32Array(n), dz: new Float32Array(n),
    far: new Float32Array(n), keep: new Float32Array(n * NW), keepR: new Float32Array(n),
    // still water: how much sky it mirrors, and where its mirrored ray points
    fr0: new Float32Array(n), s0x: new Float32Array(n), s0y: new Float32Array(n),
    // the cell's dice: for its character, its spark, and (for a floating light's reflection) its facet
    dice: new Float32Array(n), spark: new Float32Array(n),
    fa: new Float32Array(n), fr: new Float32Array(n), fm: new Float32Array(n), fb: new Float32Array(n),
    // what a frame works out: light for the glyph, the point, the wash, the light's colour
    g: new Float32Array(n), s: new Float32Array(n), wash: new Float32Array(n * 3), col: new Float32Array(n * 3),
  };
  for (let r = 0; r < rows; r++)
    for (let c = 0; c < cols; c++) {
      const i = r * cols + c;
      const px = ((c + 0.5) * cw - 0.5 * W) / H, py = -((r + 0.5) * ch - 0.5 * H) / H;
      let dx = px * FOV, dy = -0.7071 + py * FOV * 0.7071, dz = 0.7071 + py * FOV * 0.7071;
      const l = Math.hypot(dx, dy, dz);
      dx /= l, dy /= l, dz /= l;
      const tH = CAMH / -dy;
      cells.wx[i] = dx * tH;
      cells.wy[i] = dz * tH;
      cells.dx[i] = dx, cells.dy[i] = dy, cells.dz[i] = dz;
      const fw = (((tH * ch) / H) * FOV) / -dy; // how much water one cell covers, the long way
      for (let k = 0; k < NW; k++) cells.keep[i * NW + k] = 1 - smooth(0.25, 0.6, fw / LAM[k]);
      cells.keepR[i] = 1 - smooth(0.25, 0.6, fw / RING_L);
      cells.fr0[i] = F0 + (1 - F0) * (1 + dy) ** 3;
      cells.s0x[i] = dx / Math.max(-dy, 0.15);
      cells.s0y[i] = dz / Math.max(-dy, 0.15);
      cells.far[i] = smooth(9, 13.5, tH);
      const hb = hash(c, r, 4), h5 = hash(c, r, 5);
      cells.dice[i] = 0.7 + 0.6 * hash(c, r, 9);
      cells.spark[i] = h5 > 0.55 ? 0.3 + 1.2 * hb * hb : 0;
      cells.fa[i] = TAU * hash(c, r, 1);
      cells.fr[i] = 0.1 + 0.25 * hash(c, r, 3);
      cells.fm[i] = 0.06 * Math.sqrt(-2 * Math.log(Math.max(1e-4, hash(c, r, 2)))) * (h5 > 0.8 ? 2.6 : 1);
      cells.fb[i] = 0.45 + 1.55 * hb * hb;
    }
}

// LIGHT_FS in JS: every cell's light for the frame in F
function compute() {
  const { cols, rows, cw, ch } = dims, n = cols * rows, t = F.t, ph = F.ph, nl = lamps.length, nd = drops.length;
  const C = cells, G = SET.glint, WA = SET.water;
  const fl = F.flash;
  // the cells drops are landing in: cell -> the drop
  const landing = new Map();
  for (const d of drops) {
    if (d.age >= HIT) continue;
    const c = Math.floor(d.sx / cw), r = Math.floor(d.sy / ch);
    if (c < 0 || r < 0 || c >= cols || r >= rows) continue;
    const hit = (1 - d.age / HIT) * Math.min(0.6 + 0.6 * d.amp, 1.5), was = landing.get(r * cols + c);
    if (!was || hit > was.hit) landing.set(r * cols + c, { hit, d });
  }
  for (let i = 0; i < n; i++) {
    const wx = C.wx[i], wy = C.wy[i];
    let cr = G[0], cg = G[1], cb = G[2];
    const wwx = wx + 0.7 * Math.sin(wy * 0.31 + t * 0.07) + 0.3 * Math.sin(wy * 0.83 + wx * 0.4 + 1.3);
    const wwy = wy + 0.7 * Math.sin(wx * 0.27 - t * 0.05) + 0.3 * Math.sin(wx * 0.71 - wy * 0.3 + t * 0.04);
    const wrx = wwx + 0.14 * Math.sin(wwy * 2.3 + wwx * 0.9 + t * 0.3);
    const wry = wwy + 0.14 * Math.sin(wwx * 2.1 - wwy * 1.1 - t * 0.25);
    let gx = 0, gy = 0, vr = 0;
    for (let k = 0; k < NW; k++) {
      let st = ST[k], X = wwx, Y = wwy;
      if (k >= NSWELL) {
        // ripples come in drifting patches and their lines wander: never a regular weave
        st *= 0.85 * (0.55 + 0.45 * Math.sin((wwx * PX[k] + wwy * PY[k]) * 0.45 + k * 2.1 + t * 0.05));
        X = wrx;
        Y = wry;
      }
      const keep = C.keep[i * NW + k]; // waves finer than a cell become roughness
      if (keep > 0) {
        const v = st * Math.cos((DX[k] * X + DY[k] * Y) * K[k] - ph[k] + k * 1.7) * keep;
        gx += DX[k] * v;
        gy += DY[k] * v;
      }
      vr += st * st * 0.5 * (1 - keep * keep);
    }
    // rain: each drop a short train of ripples running outwards, fading as it widens
    if (nd) {
      const keep = C.keepR[i];
      let mr = 0, mg = 0, mb = 0, msum = 0;
      for (let q = 0; q < nd; q++) {
        const d = drops[q], ex = wx - d.x, ey = wy - d.z, r2 = ex * ex + ey * ey;
        const hi = d.R + 3 * d.wd, lo = d.R - 3 * d.wd;
        if (r2 > hi * hi || (lo > 0 && r2 < lo * lo)) continue; // not near its ring
        const rr = Math.sqrt(r2) + 1e-4, u = (rr - d.R) / d.wd, env = Math.exp(-u * u) * d.k;
        const v = (env * 0.6 * Math.cos(RING_K * (rr - d.R)) * keep) / rr;
        gx += ex * v;
        gy += ey * v;
        vr += env * env * 0.09 * (1 - keep * keep);
        if (d.msg) {
          mr += d.col[0] * env, mg += d.col[1] * env, mb += d.col[2] * env;
          msum += env;
        }
      }
      if (msum > 1e-4) {
        // a message's ring: its light is in the app's colour
        const k = clamp01(msum * 5);
        cr += (mr / msum - cr) * k;
        cg += (mg / msum - cg) * k;
        cb += (mb / msum - cb) * k;
      }
    }
    // The light: how much sky this bit of water mirrors (more the flatter you see it), and how bright
    // the sky is where its mirrored ray points
    const dx = C.dx[i], dy = C.dy[i], dz = C.dz[i];
    const il = 1 / Math.sqrt(gx * gx + 1 + gy * gy), cosv = (dx * gx - dy + dz * gy) * il;
    const fr = F0 + (1 - F0) * (1 - clamp01(cosv)) ** 3;
    const rdx = dx - 2 * cosv * gx * il, rdy = dy + 2 * cosv * il, rdz = dz - 2 * cosv * gy * il, rm = Math.max(rdy, 0.15);
    const L = fr * cloud(rdx / rm, rdz / rm, t) * SKY, L0 = C.fr0[i] * cloud(C.s0x[i], C.s0y[i], t) * SKY;
    let glint = Math.max(L - LIFT * L0, 0) * GAIN * C.dice[i];
    const water = L * 4;
    // a small spark only on the steepest fresh crests
    let s = smooth(0.8, 1.7, glint) * C.spark[i];
    // the landing's spark: white for rain, the app's colour for a message's drop
    const land = landing.get(i);
    if (land) {
      s = Math.max(s, 1.5 * land.hit);
      const k = land.d.msg * 0.85;
      cr = 1 + (land.d.col[0] - 1) * k;
      cg = 1 + (land.d.col[1] - 1) * k;
      cb = 1 + (land.d.col[2] - 1) * k;
    }
    glint *= 1 + 1.2 * fl;
    s *= 1 + 0.8 * fl;
    // the floating lights: the light itself, and its reflection where the water tilts right for it
    let lg = 0, ls = 0, wsum = 0, lr = 0, lgn = 0, lb = 0, hr = 0, hg = 0, hb = 0;
    if (nl) {
      const cx = ((i % cols) + 0.5) * cw, cy = (Math.floor(i / cols) + 0.5) * ch;
      const ma = C.fa[i] + t * C.fr[i], s0 = 0.001 * (2 - C.far[i]), ts = s0 + vr * 0.5;
      for (let q = 0; q < nl; q++) {
        const Lm = lamps[q], ex = wx - Lm.wx, ey = wy - Lm.wy;
        if (ex < -1.5 || ex > 1.5 || ey > 1 || ey < -STREAK - 0.6) continue;
        const env = Math.exp(-((ex / 0.4) ** 2)) * smooth(-STREAK, -STREAK * 0.55, ey) * (1 - smooth(-0.1, 0.12, ey)) * (1 + (0.5 * ey) / STREAK);
        // a wavering path of light: lit where the water's sideways tilt matches how far off the line it is
        const lx = gx - ex * 0.7, ly = (gy + 0.03) * 0.6;
        const tl = 0.0012 + vr;
        let gj = 1.1 * env * (0.0012 / tl) * Math.exp(-(lx * lx + ly * ly) / (2 * tl));
        const fx = lx + 0.6 * C.fm[i] * Math.cos(ma), fy = ly + 0.6 * C.fm[i] * Math.sin(ma), t3 = ts * 3;
        let sj = smooth(0.2, 0.9, ((s0 * 3) / t3) * Math.exp(-(fx * fx + fy * fy) / (2 * t3))) * C.fb[i] * env;
        const rx = cx - Lm.sx, ry = cy - Lm.sy, d = (rx * rx + ry * ry) / (ch * ch);
        if (Math.abs(rx) < cw * 0.5 && Math.abs(ry) < ch * 0.5) sj += 1.6;
        gj = (gj + 3 * Math.exp(-d / 0.3)) * Lm.lit;
        sj *= Lm.lit;
        const halo = Math.exp(-d / 14) * Lm.lit, wj = gj + POINT * sj + 0.5 * halo, wa = 0.16 * Math.min(gj, 2.6) + 0.3 * halo;
        lg += gj + POINT * sj;
        ls += sj;
        wsum += wj;
        lr += Lm.col[0] * wj, lgn += Lm.col[1] * wj, lb += Lm.col[2] * wj;
        hr += Lm.col[0] * wa, hg += Lm.col[1] * wa, hb += Lm.col[2] * wa;
      }
    }
    const sky = glint + POINT * s;
    C.g[i] = sky + lg;
    C.s[i] = s + ls;
    const j = i * 3, base = (0.04 + 0.34 * water) * WATER_ON, glow = 0.16 * Math.min(glint, 2.6);
    C.wash[j] = WA[0] * base + cr * glow + hr;
    C.wash[j + 1] = WA[1] * base + cg * glow + hg;
    C.wash[j + 2] = WA[2] * base + cb * glow + hb;
    if (wsum > 1e-4) {
      // lit mostly by a floating light: its colour
      const k = wsum / (wsum + sky + 0.02);
      cr += (lr / wsum - cr) * k;
      cg += (lgn / wsum - cg) * k;
      cb += (lb / wsum - cb) * k;
    }
    C.col[j] = cr;
    C.col[j + 1] = cg;
    C.col[j + 2] = cb;
  }
}

// ---- the GPU renderer ----
const f1 = (v) => v.toFixed(5);
const arr = (a) => `float[${a.length}](${a.map(f1).join(", ")})`;
const LIGHT_FS = `#version 300 es
precision highp float;
uniform vec2 uCell, uRes; // CSS px
uniform float uT, uFlash, uWaterOn;
uniform float uPh[${NW}];
uniform vec3 uGlint, uWater;
uniform vec4 uDrop[${MAX_DROPS}]; // a ring: its middle on the water (x, z), how far out it is, how wide
uniform vec4 uDropC[${MAX_DROPS}]; // its colour, 1 = a message's
uniform vec4 uDropS[${MAX_DROPS}]; // where it landed on the screen (CSS px), how strong the ring is now, the landing's spark
uniform vec4 uLamp[${MAX_LAMPS}]; // a floating light: on the water (x, z), on the screen (CSS px)
uniform vec4 uLampC[${MAX_LAMPS}]; // its colour, how lit (0: none)
layout(location = 0) out vec4 o0; // light for the glyph, the point, far
layout(location = 1) out vec4 o1; // the wash
layout(location = 2) out vec4 o2; // the light's colour
const float LAM[${NW}] = ${arr(LAM)};
const float KK[${NW}] = ${arr(K)};
const float DX[${NW}] = ${arr(DX)};
const float DY[${NW}] = ${arr(DY)};
const float ST[${NW}] = ${arr(ST)};
const float PX[${NW}] = ${arr(PX)};
const float PY[${NW}] = ${arr(PY)};
// common.js hash(x, y, z): the same 32-bit integer maths
float hash3(int x, int y, int z) {
  uint h = uint(x) * 374761393u + uint(y) * 668265263u + uint(z) * 2147483647u;
  h = (h ^ (h >> 13u)) * 1274126177u;
  h = h ^ (h >> 16u);
  return float(h) / 4294967296.0;
}
float cloud(vec2 p) {
  return 0.6 + 0.4 * sin(p.x * 1.3 + 0.8 * sin(p.y * 0.9 + uT * 0.01)) * sin(p.y * 1.1 + 1.0);
}
void main() {
  ivec2 c = ivec2(gl_FragCoord.xy);
  vec2 px = (vec2(c) + 0.5) * uCell;
  vec2 p = (px - 0.5 * uRes) / uRes.y;
  p.y = -p.y;
  vec3 dir = normalize(vec3(p.x * ${f1(FOV)}, -0.7071 + p.y * ${f1(FOV)} * 0.7071, 0.7071 + p.y * ${f1(FOV)} * 0.7071));
  float tH = ${f1(CAMH)} / -dir.y;
  vec2 w = dir.xz * tH;
  float fw = tH * uCell.y / uRes.y * ${f1(FOV)} / -dir.y;

  vec3 gcol = uGlint;
  vec2 ww = w + 0.7 * vec2(sin(w.y * 0.31 + uT * 0.07), sin(w.x * 0.27 - uT * 0.05)) + 0.3 * vec2(sin(w.y * 0.83 + w.x * 0.4 + 1.3), sin(w.x * 0.71 - w.y * 0.3 + uT * 0.04));
  vec2 wr = ww + 0.14 * vec2(sin(ww.y * 2.3 + ww.x * 0.9 + uT * 0.3), sin(ww.x * 2.1 - ww.y * 1.1 - uT * 0.25));
  vec2 g = vec2(0.0);
  float vr = 0.0;
  for (int k = 0; k < ${NW}; k++) {
    float fk = float(k);
    float st = ST[k];
    vec2 wi = ww;
    if (k >= ${NSWELL}) {
      st *= 0.85 * (0.55 + 0.45 * sin((ww.x * PX[k] + ww.y * PY[k]) * 0.45 + fk * 2.1 + uT * 0.05));
      wi = wr;
    }
    float keep = 1.0 - smoothstep(0.25, 0.6, fw / LAM[k]);
    float v = st * cos((DX[k] * wi.x + DY[k] * wi.y) * KK[k] - uPh[k] + fk * 1.7) * keep;
    g += vec2(DX[k], DY[k]) * v;
    vr += st * st * 0.5 * (1.0 - keep * keep);
  }
  // rain: each drop a short train of ripples running outwards, fading as it widens
  float splash = 0.0, splashMsg = 0.0;
  vec3 splashC = vec3(1.0);
  {
    float keep = 1.0 - smoothstep(0.25, 0.6, fw / ${f1(RING_L)});
    vec3 csum = vec3(0.0);
    float msum = 0.0;
    for (int j = 0; j < ${MAX_DROPS}; j++) {
      vec4 d = uDrop[j], ds = uDropS[j];
      if (ds.z <= 0.0 && ds.w <= 0.0) continue;
      // the landing's spark, in the cell it lands in
      vec2 r = px - ds.xy;
      if (ds.w > splash && abs(r.x) < uCell.x * 0.5 && abs(r.y) < uCell.y * 0.5) {
        splash = ds.w;
        splashMsg = uDropC[j].a;
        splashC = uDropC[j].rgb;
      }
      vec2 v = w - d.xy;
      float rr = length(v) + 1e-4;
      if (abs(rr - d.z) > 3.0 * d.w) continue; // not near its ring
      float u = (rr - d.z) / d.w, env = exp(-u * u) * ds.z;
      g += v / rr * env * 0.6 * cos(${f1(RING_K)} * (rr - d.z)) * keep;
      vr += env * env * 0.09 * (1.0 - keep * keep);
      csum += uDropC[j].rgb * env * uDropC[j].a;
      msum += env * uDropC[j].a;
    }
    // a message's ring: its light is in the app's colour
    if (msum > 1e-4) gcol = mix(gcol, csum / msum, clamp(msum * 5.0, 0.0, 1.0));
  }
  // The light: how much sky this bit of water mirrors (more the flatter you see it), and how bright
  // the sky is where its mirrored ray points
  vec3 nrm = normalize(vec3(-g.x, 1.0, -g.y));
  float fr = ${f1(F0)} + ${f1(1 - F0)} * pow(1.0 - clamp(dot(-dir, nrm), 0.0, 1.0), 3.0);
  float fr0 = ${f1(F0)} + ${f1(1 - F0)} * pow(1.0 + dir.y, 3.0); // still water
  vec3 rd = reflect(dir, nrm);
  float L = fr * cloud(rd.xz / max(rd.y, 0.15)) * ${f1(SKY)}, L0 = fr0 * cloud(dir.xz / max(-dir.y, 0.15)) * ${f1(SKY)};
  float hb = hash3(c.x, c.y, 4), h5 = hash3(c.x, c.y, 5);
  float glint = max(L - ${f1(LIFT)} * L0, 0.0) * ${f1(GAIN)} * (0.7 + 0.6 * hash3(c.x, c.y, 9));
  float water = L * 4.0;
  // a small spark only on the steepest fresh crests
  float s = smoothstep(0.8, 1.7, glint) * (h5 > 0.55 ? 0.3 + 1.2 * hb * hb : 0.0);
  // the landing's spark: white for rain, the app's colour for a message's drop
  if (splash > 0.0) {
    s = max(s, 1.5 * splash);
    gcol = mix(vec3(1.0), splashC, splashMsg * 0.85);
  }
  glint *= 1.0 + 1.2 * uFlash;
  s *= 1.0 + 0.8 * uFlash;
  // the floating lights: the light itself, and its reflection where the water tilts right for it
  float far = smoothstep(9.0, 13.5, tH);
  float ma = 6.2831853 * hash3(c.x, c.y, 1) + uT * (0.1 + 0.25 * hash3(c.x, c.y, 3));
  float mr = 0.06 * sqrt(-2.0 * log(max(1e-4, hash3(c.x, c.y, 2)))) * (h5 > 0.8 ? 2.6 : 1.0);
  float s0 = 0.001 * (2.0 - far), ts = s0 + vr * 0.5;
  float lg = 0.0, ls = 0.0, wsum = 0.0;
  vec3 lc = vec3(0.0), lh = vec3(0.0);
  for (int j = 0; j < ${MAX_LAMPS}; j++) {
    float lit = uLampC[j].a;
    if (lit <= 0.0) continue;
    vec2 e = w - uLamp[j].xy;
    if (abs(e.x) > 1.5 || e.y > 1.0 || e.y < -${f1(STREAK + 0.6)}) continue;
    float q = e.x / 0.4;
    float env = exp(-q * q) * smoothstep(-${f1(STREAK)}, -${f1(STREAK * 0.55)}, e.y) * (1.0 - smoothstep(-0.1, 0.12, e.y)) * (1.0 + 0.5 * e.y / ${f1(STREAK)});
    vec2 l = vec2(g.x - e.x * 0.7, (g.y + 0.03) * 0.6);
    float tl = 0.0012 + vr;
    float gj = 1.1 * env * (0.0012 / tl) * exp(-dot(l, l) / (2.0 * tl));
    vec2 fd = l + 0.6 * mr * vec2(cos(ma), sin(ma));
    float t3 = ts * 3.0;
    float sj = smoothstep(0.2, 0.9, (s0 * 3.0 / t3) * exp(-dot(fd, fd) / (2.0 * t3))) * (0.45 + 1.55 * hb * hb) * env;
    vec2 r = px - uLamp[j].zw;
    float d = dot(r, r) / (uCell.y * uCell.y);
    if (abs(r.x) < uCell.x * 0.5 && abs(r.y) < uCell.y * 0.5) sj += 1.6;
    gj = (gj + 3.0 * exp(-d / 0.3)) * lit;
    sj *= lit;
    float halo = exp(-d / 14.0) * lit, wj = gj + ${f1(POINT)} * sj + 0.5 * halo;
    lg += gj + ${f1(POINT)} * sj;
    ls += sj;
    wsum += wj;
    lc += uLampC[j].rgb * wj;
    lh += uLampC[j].rgb * (0.16 * min(gj, 2.6) + 0.3 * halo);
  }
  float sky = glint + ${f1(POINT)} * s;
  o0 = vec4(sky + lg, s + ls, far, 1.0);
  o1 = vec4(uWater * (0.04 + 0.34 * water) * uWaterOn + gcol * 0.16 * min(glint, 2.6) + lh, 1.0);
  if (wsum > 1e-4) gcol = mix(gcol, lc / wsum, wsum / (wsum + sky + 0.02));
  o2 = vec4(gcol, 1.0);
}`;

// The bloom of a point `s` bright, `far` (0 near, 1 far off), at offset r (CSS
// px) from its cell's centre: a round glow and a thin cross, faded out before
// the edge of the cells looked at so none is cut off square. bloomAt() below
// is the same in JS.
const BLOOM_GLSL = `
float bloomAt(float s, float far, vec2 r) {
  float size = uCell.y * (0.34 + 0.26 * min(s, 1.6)) * (1.35 - 0.55 * far);
  float round = exp(-dot(r, r) / (size * size));
  float flare = exp(-abs(r.y) / 1.1) * exp(-abs(r.x) / (size * 1.6)) + exp(-abs(r.x) / 1.1) * exp(-abs(r.y) / (size * 1.1));
  float fade = (1.0 - smoothstep(0.55, 1.0, abs(r.x) / (${f1(REACH_X + 0.5)} * uCell.x))) * (1.0 - smoothstep(0.55, 1.0, abs(r.y) / (${f1(REACH_Y + 0.5)} * uCell.y)));
  return (round + 0.55 * flare) * fade;
}`;
const bloomSize = (s, far, ch) => ch * (0.34 + 0.26 * Math.min(s, 1.6)) * (1.35 - 0.55 * far);
function bloomAt(size, rx, ry, cw, ch) {
  const round = Math.exp(-(rx * rx + ry * ry) / (size * size));
  const flare = Math.exp(-Math.abs(ry) / 1.1) * Math.exp(-Math.abs(rx) / (size * 1.6)) + Math.exp(-Math.abs(rx) / 1.1) * Math.exp(-Math.abs(ry) / (size * 1.1));
  const fade = (1 - smooth(0.55, 1, Math.abs(rx) / ((REACH_X + 0.5) * cw))) * (1 - smooth(0.55, 1, Math.abs(ry) / ((REACH_Y + 0.5) * ch)));
  return (round + 0.55 * flare) * fade;
}

const SCREEN_FS = `#version 300 es
precision highp float;
uniform sampler2D uL0, uL1, uL2;
uniform vec2 uCell;
uniform float uDpr, uCanvasH;
out vec4 o;
${GLYPH_GLSL}
${BLOOM_GLSL}
void main() {
  vec2 css = vec2(gl_FragCoord.x, uCanvasH - gl_FragCoord.y) / uDpr;
  ivec2 size = textureSize(uL0, 0);
  ivec2 c = clamp(ivec2(floor(css / uCell)), ivec2(0), size - 1);
  // behind the characters: the cells' wash, blended smoothly
  vec3 col = texture(uL1, css / (uCell * vec2(size))).rgb;
  // and the bloom of the points in this cell and the cells round it
  for (int dy = -${REACH_Y}; dy <= ${REACH_Y}; dy++)
    for (int dx = -${REACH_X}; dx <= ${REACH_X}; dx++) {
      ivec2 n = c + ivec2(dx, dy);
      if (n.x < 0 || n.y < 0 || n.x >= size.x || n.y >= size.y) continue;
      vec4 a = texelFetch(uL0, n, 0);
      if (a.y < 0.04) continue;
      vec3 scol = mix(texelFetch(uL2, n, 0).rgb, vec3(1.0), 0.45);
      col += scol * (0.6 * a.y * bloomAt(a.y, a.z, css - (vec2(n) + 0.5) * uCell));
    }
  // the cell's character: . : ; + * # @ by brightness, so a ring's lit side has a hot middle and a dim rim
  float g = texelFetch(uL0, c, 0).x;
  if (g > ${f1(EDGES[0])}) {
    float slot = ${EDGES.slice(1).map((e, i) => `g < ${f1(e)} ? ${i}.0 : `).join("")}${EDGES.length - 1}.0;
    vec3 gcol = texelFetch(uL2, c, 0).rgb;
    vec3 ink = gcol * (0.3 + 0.7 * clamp(g * 0.9, 0.0, 1.0));
    ink = mix(ink, vec3(1.0), clamp((g - 1.2) * 0.6, 0.0, 0.85));
    vec3 q = clamp(floor(ink * 255.0 / 6.0 + 0.5) * 6.0, 0.0, 255.0); // colours in steps of 6, like the CPU's
    col += q / 255.0 * glyphInk(slot, q, (css - vec2(c) * uCell) * uDpr);
  }
  o = vec4(col, 1.0);
}`;

function createGL(canvas) {
  const gl = gpuContext(canvas, STILL);
  if (!gl) return null;
  let light, screen;
  try {
    light = compile(gl, QUAD_VS, LIGHT_FS);
    screen = compile(gl, QUAD_VS, SCREEN_FS);
  } catch (e) {
    console.warn("afterglow: GPU pond unavailable, using the CPU:", e.message);
    return null;
  }
  const vao = gl.createVertexArray();
  const atlas = gl.createTexture();
  let g = null;
  const dropU = new Float32Array(MAX_DROPS * 4), dropCU = new Float32Array(MAX_DROPS * 4), dropSU = new Float32Array(MAX_DROPS * 4);
  const lampU = new Float32Array(MAX_LAMPS * 4), lampCU = new Float32Array(MAX_LAMPS * 4);
  return {
    resize() {
      const { dpr, cw, ch, cols, rows, fontPx, font } = dims;
      if (g) g.tex.forEach((t) => gl.deleteTexture(t)), gl.deleteFramebuffer(g.fbo);
      // three cell-sized textures drawn in one pass; the wash is read blended
      const tex = [0, 1, 2].map(() => floatTex(gl, cols, rows));
      gl.bindTexture(gl.TEXTURE_2D, tex[1]);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      const fbo = gl.createFramebuffer();
      gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);
      tex.forEach((t, i) => gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0 + i, gl.TEXTURE_2D, t, 0));
      gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1, gl.COLOR_ATTACHMENT2]);
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      g = { tex, fbo, ...buildAtlas(gl, atlas, RAMP, { cw, ch, dpr, fontPx, font }) };
    },
    draw() {
      if (!g) return;
      const { W, H, dpr, cw, ch, cols, rows } = dims;
      gl.bindVertexArray(vao);
      // 1. every cell's light (the textures are not bound for reading meanwhile)
      for (let i = 0; i < 4; i++) {
        gl.activeTexture(gl.TEXTURE0 + i);
        gl.bindTexture(gl.TEXTURE_2D, null);
      }
      gl.bindFramebuffer(gl.FRAMEBUFFER, g.fbo);
      gl.viewport(0, 0, cols, rows);
      gl.useProgram(light.p);
      const u = light.u;
      gl.uniform2f(u.uCell, cw, ch);
      gl.uniform2f(u.uRes, W, H);
      gl.uniform1f(u.uT, F.t);
      gl.uniform1f(u.uFlash, F.flash);
      gl.uniform1f(u.uWaterOn, WATER_ON);
      gl.uniform1fv(u["uPh[0]"], F.ph);
      gl.uniform3fv(u.uGlint, SET.glint);
      gl.uniform3fv(u.uWater, SET.water);
      dropU.fill(0), dropCU.fill(0), dropSU.fill(0);
      drops.forEach((d, j) => {
        dropU.set([d.x, d.z, d.R, d.wd], j * 4);
        dropCU.set([d.col[0], d.col[1], d.col[2], d.msg], j * 4);
        // the cell it lands in, as the CPU finds it: that cell's middle
        const hit = d.age < HIT ? (1 - d.age / HIT) * Math.min(0.6 + 0.6 * d.amp, 1.5) : 0;
        dropSU.set([(Math.floor(d.sx / cw) + 0.5) * cw, (Math.floor(d.sy / ch) + 0.5) * ch, d.k, hit], j * 4);
      });
      gl.uniform4fv(u["uDrop[0]"], dropU);
      gl.uniform4fv(u["uDropC[0]"], dropCU);
      gl.uniform4fv(u["uDropS[0]"], dropSU);
      lampCU.fill(0);
      lamps.forEach((l, j) => {
        lampU.set([l.wx, l.wy, l.sx, l.sy], j * 4);
        lampCU.set([l.col[0], l.col[1], l.col[2], l.lit], j * 4);
      });
      gl.uniform4fv(u["uLamp[0]"], lampU);
      gl.uniform4fv(u["uLampC[0]"], lampCU);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      // 2. characters, wash and bloom to the screen
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.useProgram(screen.p);
      g.tex.forEach((t, i) => {
        gl.activeTexture(gl.TEXTURE0 + i);
        gl.bindTexture(gl.TEXTURE_2D, t);
        gl.uniform1i(screen.u[`uL${i}`], i);
      });
      gl.activeTexture(gl.TEXTURE3);
      gl.bindTexture(gl.TEXTURE_2D, atlas);
      gl.uniform1i(screen.u.uAtlas, 3);
      gl.uniform1f(screen.u.uAtlasW, g.slotW);
      gl.uniform1f(screen.u.uAtlasH, g.slotH);
      gl.uniform2f(screen.u.uCell, cw, ch);
      gl.uniform1f(screen.u.uDpr, dpr);
      gl.uniform1f(screen.u.uCanvasH, canvas.height);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
  };
}

// ---- the CPU renderer ----
function createCPU(canvas) {
  const ctx = canvas.getContext("2d", { alpha: false });
  if (!ctx) return null;
  const small = document.createElement("canvas"); // the wash: one pixel per cell, drawn stretched and blended
  const sctx = small.getContext("2d");
  let img = null;
  const sprites = new Map(); // a point's bloom, by size and colour
  const styles = new Map();
  const SIZES = 14;
  function sprite(sizeStep, r, g, b) {
    const key = (sizeStep << 15) | ((r >> 3) << 10) | ((g >> 3) << 5) | (b >> 3);
    let s = sprites.get(key);
    if (s) return s;
    if (sprites.size > 600) sprites.clear();
    const { dpr, cw, ch } = dims;
    const size = ch * (0.26 + (sizeStep / (SIZES - 1)) * 0.78); // bloomSize() runs from 0.27 to 1.02 rows
    const w = Math.ceil((2 * REACH_X + 1) * cw * dpr), h = Math.ceil((2 * REACH_Y + 1) * ch * dpr);
    s = document.createElement("canvas");
    s.width = w;
    s.height = h;
    const sc = s.getContext("2d"), d = sc.createImageData(w, h);
    for (let y = 0; y < h; y++)
      for (let x = 0; x < w; x++) {
        const v = bloomAt(size, (x + 0.5 - w / 2) / dpr, (y + 0.5 - h / 2) / dpr, cw, ch);
        const p = (y * w + x) * 4;
        d.data[p] = r;
        d.data[p + 1] = g;
        d.data[p + 2] = b;
        d.data[p + 3] = Math.min(255, (v / 2.2) * 255); // the middle is up to 2.1: drawn 2.2 times as strong
      }
    sc.putImageData(d, 0, 0);
    sprites.set(key, s);
    return s;
  }
  function style(r, g, b) {
    const key = (r << 16) | (g << 8) | b;
    let s = styles.get(key);
    if (!s) styles.set(key, (s = `rgb(${r},${g},${b})`));
    return s;
  }
  return {
    resize() {
      const { dpr, cols, rows, font } = dims;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.font = font;
      ctx.textBaseline = "top";
      small.width = cols;
      small.height = rows;
      img = sctx.createImageData(cols, rows);
      for (let i = 3; i < img.data.length; i += 4) img.data[i] = 255;
      sprites.clear();
      layoutCells();
    },
    draw() {
      if (!cells) return;
      const { cw, ch, cols, rows } = dims, n = cols * rows, C = cells;
      compute();
      ctx.globalCompositeOperation = "source-over";
      ctx.globalAlpha = 1;
      for (let i = 0; i < n; i++) {
        img.data[i * 4] = Math.min(255, C.wash[i * 3] * 255);
        img.data[i * 4 + 1] = Math.min(255, C.wash[i * 3 + 1] * 255);
        img.data[i * 4 + 2] = Math.min(255, C.wash[i * 3 + 2] * 255);
      }
      sctx.putImageData(img, 0, 0);
      ctx.imageSmoothingEnabled = true;
      ctx.imageSmoothingQuality = "low"; // plain blending between cells, like the GPU's
      ctx.drawImage(small, 0, 0, cols * cw, rows * ch);
      // light adds up from here on
      ctx.globalCompositeOperation = "lighter";
      const bw = (2 * REACH_X + 1) * cw, bh = (2 * REACH_Y + 1) * ch;
      const groups = new Map();
      for (let r = 0; r < rows; r++)
        for (let c = 0; c < cols; c++) {
          const i = r * cols + c, s = C.s[i], g = C.g[i];
          if (s >= 0.04) {
            const size = bloomSize(s, C.far[i], ch);
            const step = Math.max(0, Math.min(SIZES - 1, Math.round(((size / ch - 0.26) / 0.78) * (SIZES - 1))));
            const j = i * 3;
            const sp = sprite(step, Math.round((C.col[j] * 0.55 + 0.45) * 255), Math.round((C.col[j + 1] * 0.55 + 0.45) * 255), Math.round((C.col[j + 2] * 0.55 + 0.45) * 255));
            // 0.6 s of the bloom; the sprite holds it 2.2 times too dim
            for (let a = 0.6 * s * 2.2; a > 0.01; a -= 1) {
              ctx.globalAlpha = Math.min(1, a);
              ctx.drawImage(sp, (c + 0.5) * cw - bw / 2, (r + 0.5) * ch - bh / 2, bw, bh);
            }
          }
          if (g > EDGES[0]) {
            let slot = 0;
            while (slot < EDGES.length - 1 && g >= EDGES[slot + 1]) slot++;
            const j = i * 3, k = 0.3 + 0.7 * clamp01(g * 0.9), wh = Math.min(0.85, Math.max(0, (g - 1.2) * 0.6));
            const q = (v) => Math.max(0, Math.min(255, Math.round(((v * k + (1 - v * k) * wh) * 255) / 6) * 6));
            const st = style(q(C.col[j]), q(C.col[j + 1]), q(C.col[j + 2]));
            let list = groups.get(st);
            if (!list) groups.set(st, (list = []));
            list.push(c, r, RAMP[slot]);
          }
        }
      ctx.globalAlpha = 1;
      for (const [st, list] of groups) {
        ctx.fillStyle = st;
        for (let i = 0; i < list.length; i += 3) ctx.fillText(list[i + 2], list[i] * cw, list[i + 1] * ch);
      }
      ctx.globalCompositeOperation = "source-over";
    },
  };
}

// ---- the page ----
const LABEL = "Rain on a still pond seen from above under an overcast sky: pale water far off, dark water near, and rings spreading from each drop, drawn in glowing characters.";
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
let R = wantGPU() ? createGL(canvas) : null;
function useCPU() {
  // a canvas that was (or was tried as) WebGL stays WebGL: start a fresh one
  const fresh = newCanvas();
  canvas.replaceWith(fresh);
  canvas = fresh;
  R = createCPU(canvas);
  document.documentElement.dataset.renderer = "cpu";
}
if (R) {
  document.documentElement.dataset.renderer = "gpu";
  canvas.addEventListener("webglcontextlost", (e) => {
    e.preventDefault();
    console.warn("afterglow: GPU context lost, switching pond to the CPU");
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
  const fontPx = Math.max(6, Math.min(11, H / 110));
  const font = `700 ${fontPx}px "JetBrains Mono", ui-monospace, Menlo, Consolas, monospace`;
  measure.font = font;
  const cw = wholePx(measure.measureText("M").width, dpr), ch = wholePx(fontPx * 1.02, dpr);
  dims = { W, H, dpr, cw, ch, cols: Math.ceil(W / cw), rows: Math.ceil(H / ch), fontPx, font };
  R.resize();
}

const start = performance.now();
let lastMs = 0;
function render(now) {
  setFrame(STILL ? STILL_AT : reduced ? 20 : (now - start) / 1000 + 20);
  const t0 = performance.now();
  R.draw();
  lastMs = performance.now() - t0;
}

if (params.has("debug")) {
  // counts and the time the last frame took here (on the GPU: only the calls, not the drawing)
  window.__pond = () => ({ renderer: document.documentElement.dataset.renderer, cells: dims.cols * dims.rows, cols: dims.cols, rows: dims.rows, frameMs: +lastMs.toFixed(2), drops: drops.length, lamps: lamps.map((l) => ({ source: l.source, x: Math.round(l.sx), y: Math.round(l.sy), lit: +l.lit.toFixed(2) })) });
  window.__pondStep = (t) => (setFrame(t), R.draw());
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
  // version does the wave maths in JS, so it runs slower
  const rate = document.documentElement.dataset.renderer === "gpu" ? 20 : 12;
  paceFrames(reduced ? 1 : preview ? 8 : Math.min(rate, num("fps", rate, 10, 60)), render);
}
