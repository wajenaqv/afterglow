// Aurora: standing under the northern lights, looking up.
//
// After two photos the owner shared (used for their feel only): a whole sky of
// wide soft curtains in green, violet up high and a magenta fold low down; or
// one teal ribbon curling up the sky in an S. The feel is shimmer's and pond's:
// a field of light that never stops moving, gathering in places, with points
// that flare and fade on the bright parts.
//
// How the light is made: an aurora is made of upright rays. Seen from below,
// upright lines all run towards the point straight overhead (above the top of
// the picture), so the streaks fan out of their own accord if a curtain's light
// depends only on where it stands on the ground and how high up the point is.
// Each cell marches up along its view ray through the layer of sky the curtains
// hang in (LOW to HIGH) and adds the light of every curtain it passes:
//   - where: four folded sheets on the ground (the many-coloured sky), or one
//     ribbon along a path worked out backwards from an S drawn on the screen;
//   - streaks: brighter and dimmer rays side by side, drifting along the curtain
//     and flickering; brighter stretches flow along it; its folds travel;
//   - height: a fairly sharp lower edge fading upwards, green low, violet high,
//     and the magenta fold low in the strongest stretches of one sheet.
// Characters only where the light is bright; the soft glow is the wash behind.
//
// Cheap on purpose, like shimmer: the march runs once per character cell, never
// per pixel. The screen pass only reads those cells.
//
// One piece of maths, twice: `compute` (JS, the CPU renderer) and LIGHT_FS (GLSL,
// the GPU renderer) are the same, line for line. Keep them in step, and compare
// ?render=cpu with ?render=gpu after any change (tools/compare.html).
//
// Reactions (signals.rs): a message is a wave of the app's colour flowing along
// the curtains, leaving a faint wash of the colour behind it that fades over the
// afterglow (at half strength it tinted the whole sky). A
// waiting app is a bright streak of rays in its colour, standing in the sky in
// a place of its own, breathing. Rest the cursor on it for 0.8 s and it's seen:
// it fades. A message for a waiting app also flares its streak. A flash
// brightens the whole sky.
//
// Options: ?tint=natural|ribbon|green (ribbon: the one teal ribbon)
// ?flow=calm|lively  ?debug (window.__aurora())

import { params, hash, cssRGB, STILL, STILL_AT, HOVER, pointer, seenLantern, fontReady, sendStill, paceFrames, wholePx, num } from "./common.js";
import { AURORA } from "./palettes.js";
import { wantGPU } from "./gpu.js";
import { GLYPH_GLSL, QUAD_VS, buildAtlas, compile, floatTex, gpuContext } from "./glyph-atlas.js";
import { trackApps, now as clock } from "./waiting.js";

const reduced = !STILL && matchMedia("(prefers-reduced-motion: reduce)").matches;
const preview = params.has("preview");

const TINT = params.get("tint");
const SET = AURORA[TINT] ?? AURORA.natural;
const RIBBON = TINT === "ribbon" ? 1 : 0;
const FLOW = { calm: 0.6, lively: 1.8 }[params.get("flow")] ?? 1;

// ---- the view and the sky the curtains hang in ----
const PITCH = 0.6, FOVK = 1.25; // looking up 34 degrees; the screen's height spans 2 atan(0.625)
const FWD = [0, Math.sin(PITCH), Math.cos(PITCH)], UP = [0, Math.cos(PITCH), -Math.sin(PITCH)];
const LOW = 1.0, HIGH = 5.5, FAR = 22; // the curtains' bottom and top; how far off they are drawn
const STEPS = 32;
const NS = 6; // the many curtains
// where each curtain's line runs on average (its folds swing it 0.85 either way)
const BASE = Array.from({ length: NS }, (_, s) => -0.4 + 1.5 * s + 0.35 * s * s);
const CA = 0.82, SA = 0.57; // the many curtains run at an angle across the view
const GAIN = 1.0; // the curtains' light
const LGAIN = 2.6; // a waiting app's streak
// the ribbon's path on the ground (x right, z ahead), worked out backwards from an S drawn
// on the screen: up from the lower left, a kink back left, then sweeping up to the top right
const RIB = [[-7.53, 11.38], [-1.4, 3.14], [-1.19, 1.63], [-0.57, 1.05], [0.11, 0.85], [0.64, 0.65], [1.06, 0.52]];
const RAMP = ".:;+*#@"; // no - or =: rows of them read as scanlines
const EDGES = [0.07, 0.2, 0.38, 0.6, 0.95, 1.6, 2.3]; // light -> which of RAMP
const POINT = 2.4; // how much a point of light adds to its cell's light
const REACH_X = 3, REACH_Y = 2; // cells a point's bloom reaches, each way
const MAX_LAMPS = 8, MAX_MSG = 4;
// where waiting apps' streaks stand, as shares of the screen (the foot of the streak): clear of the left fifth
const SPOTS = [[0.62, 0.5], [0.82, 0.42], [0.42, 0.56], [0.72, 0.3], [0.92, 0.62], [0.52, 0.34], [0.34, 0.38], [0.88, 0.22]];
const STAR = [0.85, 0.9, 1.0];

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

// ---- the screen and the ground ----
// a share of the screen -> the point at height `alt` its view ray reaches (x, z)
function toGround(u, v, alt) {
  const { W, H } = dims, px = ((u - 0.5) * W) / H, py = v - 0.5;
  const dx = px * FOVK, dy = FWD[1] - py * FOVK * UP[1], dz = FWD[2] - py * FOVK * UP[2];
  return [(dx / dy) * alt, (dz / dy) * alt];
}
// a point in the sky -> CSS px
function toScreen(x, y, z) {
  const { W, H } = dims, d = y * FWD[1] + z * FWD[2];
  return [(x / (d * FOVK)) * H + W / 2, (-(y * UP[1] + z * UP[2]) / (d * FOVK)) * H + H / 2];
}

// ---- reactions ----
const leaving = []; // streaks fading out after being seen: { i, colour, t0 }
const apps = trackApps({ keep: MAX_MSG, onSeen: (a) => leaving.push({ i: a.i, colour: a.base, t0: clock() }) });
const lamps = []; // { source, col, lit, x, z (ground), a, b (CSS px: its foot and top) }
let over = null; // the streak under the cursor: { source, at }
function placeOf(i) {
  const sp = SPOTS[((i % MAX_LAMPS) + MAX_LAMPS) % MAX_LAMPS];
  const [x, z] = toGround(sp[0], sp[1], LOW);
  return { x, z, a: toScreen(x, LOW + 0.05, z), b: toScreen(x, LOW + 1.6, z) };
}
function readLamps() {
  lamps.length = 0;
  if (!dims) return;
  for (const a of apps.waiting) {
    if (lamps.length >= MAX_LAMPS) break;
    let lit = apps.lit(a);
    for (const m of apps.messages) if (m.source === a.source && m.i < 8) lit *= 1 + 1.2 * apps.glow(m); // its message flares it
    if (over?.source === a.source) lit *= 1 - 0.6 * Math.min(1, (performance.now() - over.at) / 800); // resting on it drains it
    lamps.push({ source: a.source, col: a.colour, lit, ...placeOf(a.i) });
  }
  const tm = clock();
  for (let k = leaving.length - 1; k >= 0; k--) {
    const l = leaving[k], age = tm - l.t0;
    if (age > 1.5) leaving.splice(k, 1);
    else if (lamps.length < MAX_LAMPS) lamps.push({ source: null, col: l.colour, lit: 0.6 * (1 - age / 1.5) ** 2, ...placeOf(l.i) });
  }
  // seen: the cursor rested 0.8 s on a streak (anywhere from its foot to high up it)
  if (!HOVER || !pointer.on) return void (over = null);
  const near = Math.max(14, 0.025 * dims.H);
  const hit = lamps.find((l) => l.source && segDist(pointer.x, pointer.y, l.a, l.b) < near);
  if (!hit) over = null;
  else if (over?.source !== hit.source) over = { source: hit.source, at: performance.now() };
  else if (performance.now() - over.at > 800) {
    seenLantern(hit.source);
    over = null;
  }
}
function segDist(x, y, a, b) {
  const ex = b[0] - a[0], ey = b[1] - a[1], h = clamp01(((x - a[0]) * ex + (y - a[1]) * ey) / (ex * ex + ey * ey));
  return Math.hypot(x - a[0] - ex * h, y - a[1] - ey * h);
}

// ---- the frame's numbers, shared by both renderers ----
// T: time scaled by the flow, wrapped so the GPU's floats keep their precision (a jump every few hours)
const F = { t: 20, T: 20, flash: 0, rib: new Float32Array(14), msg: new Float32Array(MAX_MSG * 4), msgK: new Float32Array(MAX_MSG) };
function setFrame(t) {
  F.t = t;
  F.T = (t * FLOW) % 20000;
  F.flash = apps.flash();
  if (F.flash < 0.004) F.flash = 0;
  apps.tidy();
  // the ribbon's points, each swaying slowly on its own (near ones less, so it sways the same on screen)
  for (let k = 0; k < 7; k++) {
    const [x, z] = RIB[k], s = 0.1 * Math.hypot(x, z);
    F.rib[k * 2] = x + Math.sin(F.T * 0.07 + k * 1.3) * s;
    F.rib[k * 2 + 1] = z + 0.7 * Math.sin(F.T * 0.05 + k * 2.1) * s;
  }
  // messages: a wave of colour flowing along the curtains (its front, in the same units as `u`)
  F.msg.fill(0);
  F.msgK.fill(0);
  // (a message for an app that is waiting flares its streak instead: readLamps)
  apps.messages.filter((m) => m.i >= 8).slice(-MAX_MSG).forEach((m, j) => {
    const age = clock() - m.t0;
    F.msg.set([m.colour[0], m.colour[1], m.colour[2], (RIBBON ? -3 : -12) + 5 * age], j * 4);
    F.msgK[j] = apps.glow(m);
    F.msgK[j] = F.msgK[j] * Math.sqrt(F.msgK[j]); // the colour left behind fades sooner than the afterglow
  });
  readLamps();
}

// ---- the CPU renderer's cells ----
let dims = null; // { W, H, dpr, cw, ch, cols, rows, fontPx, font }
let cells = null;
function layoutCells() {
  const { W, H, cw, ch, cols, rows } = dims, n = cols * rows;
  cells = {
    dx: new Float32Array(n), dy: new Float32Array(n), dz: new Float32Array(n), jit: new Float32Array(n),
    star: new Float32Array(n * 4), flick: new Float32Array(n * 4),
    g: new Float32Array(n), s: new Float32Array(n), wash: new Float32Array(n * 3), col: new Float32Array(n * 3),
  };
  for (let r = 0; r < rows; r++)
    for (let c = 0; c < cols; c++) {
      const i = r * cols + c;
      const px = ((c + 0.5) * cw - 0.5 * W) / H, py = ((r + 0.5) * ch - 0.5 * H) / H;
      let dx = px * FOVK, dy = FWD[1] - py * FOVK * UP[1], dz = FWD[2] - py * FOVK * UP[2];
      const l = Math.hypot(dx, dy, dz);
      cells.dx[i] = dx / l, cells.dy[i] = dy / l, cells.dz[i] = dz / l;
      cells.jit[i] = hash(c, r, 51);
      cells.star.set([hash(c, r, 41), hash(c, r, 42), hash(c, r, 43), hash(c, r, 44)], i * 4);
      cells.flick.set([hash(c, r, 61), hash(c, r, 62), hash(c, r, 63), hash(c, r, 64)], i * 4);
    }
}

// the ribbon: how far a ground point is from its path, and how far along it (for the streaks)
let ribU = 0;
function ribbon(fx, fz) {
  const R = F.rib;
  let best = 1e9, acc = 0, ax = R[0], az = R[1];
  ribU = 0;
  for (let k = 1; k < 7; k++) {
    const bx = R[k * 2], bz = R[k * 2 + 1], ex = bx - ax, ez = bz - az, L = Math.sqrt(ex * ex + ez * ez);
    const h = clamp01(((fx - ax) * ex + (fz - az) * ez) / (L * L)), qx = fx - ax - ex * h, qz = fz - az - ez * h;
    const d = Math.sqrt(qx * qx + qz * qz);
    if (d < best) {
      best = d;
      ribU = acc + h * L;
    }
    acc += L;
    ax = bx;
    az = bz;
  }
  return best;
}

// The CPU's tables: what a curtain does at each place along it this frame (its line, width,
// streaks, bright stretches, ragged edge) depends only on that place and the time, so it is
// worked out once a frame at fine steps and looked up, not worked out again for every sample
// of every cell. Steps of 0.008 are much finer than the finest noise (1/17), so the
// lookups match the GPU's sums.
const U0 = -26, DU = 0.008, NU = Math.round(52 / DU) + 1; // |u| stays under FAR + the bends
const TAB = { line: new Float32Array(NS * NU), w: new Float32Array(NS * NU), str: new Float32Array(NS * NU), along: new Float32Array(NS * NU), hem: new Float32Array(NS * NU) };
function buildTables(T) {
  for (let s = 0; s < (RIBBON ? 1 : NS); s++)
    for (let k = 0, o = s * NU; k < NU; k++) {
      const u = U0 + k * DU;
      TAB.line[o + k] = -0.4 + 1.5 * s + 0.35 * s * s + 0.6 * Math.sin(u * 0.45 - T * 0.08 + s * 1.9) + 0.25 * Math.sin(u * 1.2 + T * 0.12 + s * 3.7);
      TAB.w[o + k] = 0.22 + 0.2 * n1(u * 0.6 + s * 7, 20 + s);
      TAB.str[o + k] = (0.45 + 0.55 * n1(u * 5 - T * 0.35 * (s - 1.5) + s * 13, 30 + s)) * (0.7 + 0.3 * n1(u * 17 + T * 0.7 + s * 3, 34));
      TAB.along[o + k] = RIBBON ? 0.45 + 0.55 * smooth(0.3, 0.8, n1(u * 0.3 - T * 0.1, 40)) : 0.3 + 0.7 * smooth(0.2, 0.7, n1(u * 0.3 - T * 0.1 + s * 4, 40 + s));
      TAB.hem[o + k] = 0.35 * n1(u * 0.7 - T * 0.05 + s * 5, 50 + s);
    }
}
let tablesMs = 0;
let lk = 0, lf = 0; // the last lookup's index and fraction (set by at())
function at(u) {
  const x = Math.min(NU - 1.001, Math.max(0, (u - U0) / DU));
  lk = x | 0;
  lf = x - lk;
}
const get = (tab, o) => tab[o + lk] + (tab[o + lk + 1] - tab[o + lk]) * lf;

// LIGHT_FS in JS: every cell's light for the frame in F
function compute() {
  const { cols, rows } = dims, n = cols * rows, T = F.T, t = F.t, C = cells, nl = lamps.length;
  const tb = performance.now();
  buildTables(T);
  tablesMs = performance.now() - tb;
  const LO = SET.low, HI = SET.high, FO = SET.fold;
  const sum = [0, 0, 0];
  for (let i = 0; i < n; i++) {
    const dx = C.dx[i], dy = C.dy[i], dz = C.dz[i];
    sum[0] = sum[1] = sum[2] = 0;
    const t0 = LOW / dy, t1 = Math.min(HIGH / dy, FAR);
    if (t0 < FAR) {
      const dt = (t1 - t0) / STEPS, jit = C.jit[i];
      for (let k = 0; k < STEPS; k++) {
        const tt = t0 + (k + jit) * dt, Px = dx * tt, Py = dy * tt, Pz = dz * tt, alt = Py - LOW;
        const base = smooth(0, 0.12, alt);
        let fx = RIBBON ? Px : CA * Px - SA * Pz, fz = RIBBON ? Pz : SA * Px + CA * Pz;
        const wx = 0.35 * Math.sin(fz * 0.5 + T * 0.05), wz = 0.35 * Math.sin(fx * 0.45 - T * 0.04); // the curtains bend
        fx += wx;
        fz += wz;
        if (!RIBBON) at(fx); // every curtain's tables at this place along
        for (let s = 0; s < NS; s++) {
          if (RIBBON && s > 0) break;
          const o = s * NU;
          let dzs, u, w;
          if (RIBBON) {
            dzs = ribbon(fx, fz);
            u = ribU * 1.4;
            at(fx);
            w = get(TAB.w, o) * (0.25 + 0.35 * Math.sqrt(fx * fx + fz * fz));
          } else {
            // sheet s: a folding line, the folds travelling along it
            if (Math.abs(fz - BASE[s]) > 1.75) continue; // too far from it for the lookup to matter (0.85 + 0.9)
            dzs = fz - get(TAB.line, o);
            if (Math.abs(dzs) > 0.9) continue; // past any sheet's reach
            u = fx;
            w = get(TAB.w, o);
          }
          const body = Math.exp(-(dzs * dzs) / (w * w));
          if (body < 0.01) continue;
          if (RIBBON) at(u);
          // streaks: brighter and dimmer rays side by side, drifting along the curtain and flickering
          const str = get(TAB.str, o);
          // brighter stretches flowing along it (the ribbon stays whole)
          const along = get(TAB.along, o);
          // a soft, ragged lower edge, fading upwards (the ribbon short, so it traces its S)
          const ha = alt - get(TAB.hem, o);
          const prof = smooth(0, 0.3, ha) * Math.exp(-alt / ((RIBBON ? 0.4 : 1) * (1 + 1.2 * str))) * (1 + Math.exp(-Math.max(ha, 0) / 0.3));
          let cr, cg, cb;
          if (RIBBON) {
            const k2 = 0.6 * smooth(1.5, 4, alt);
            cr = LO[0] + (HI[0] - LO[0]) * k2, cg = LO[1] + (HI[1] - LO[1]) * k2, cb = LO[2] + (HI[2] - LO[2]) * k2;
          } else {
            const k2 = smooth(1.0, 3.4, alt), pk = clamp01((s === 1 ? 0.95 : 0.1) * Math.exp(-alt / 1.2) * smooth(0.45, 0.85, along));
            cr = LO[0] + (HI[0] - LO[0]) * k2, cg = LO[1] + (HI[1] - LO[1]) * k2, cb = LO[2] + (HI[2] - LO[2]) * k2;
            cr += (FO[0] - cr) * pk, cg += (FO[1] - cg) * pk, cb += (FO[2] - cb) * pk;
          }
          let I = body * str * along * prof;
          if (RIBBON) I *= Math.min(2, Math.max(0.45, 2.2 / (1 + 0.35 * Math.sqrt(fx * fx + fz * fz)))); // even it out along the S
          // messages: a wave of the app's colour flowing along, its colour left behind to fade
          for (let j = 0; j < MAX_MSG; j++) {
            const mk = F.msgK[j];
            if (mk <= 0) continue;
            const q = (u - F.msg[j * 4 + 3]) / 1.4, front = Math.exp(-q * q) * mk;
            const m = clamp01(1.3 * front + 0.22 * mk * smooth(1.5, -1.5, q * 1.4));
            cr += (F.msg[j * 4] - cr) * m, cg += (F.msg[j * 4 + 1] - cg) * m, cb += (F.msg[j * 4 + 2] - cb) * m;
            I *= 1 + 1.2 * front;
          }
          I *= dt * GAIN;
          sum[0] += cr * I, sum[1] += cg * I, sum[2] += cb * I;
        }
        // waiting apps: a streak of rays each, standing on a spot of its own
        for (let j = 0; j < nl; j++) {
          const L = lamps[j], ex = Px - L.x, ez = Pz - L.z, d2 = ex * ex + ez * ez;
          if (d2 > 0.06) continue;
          const pil = Math.exp(-d2 / 0.005) * L.lit * base * Math.exp(-alt / 1.6) * dt * LGAIN;
          sum[0] += L.col[0] * pil, sum[1] += L.col[1] * pil, sum[2] += L.col[2] * pil;
        }
      }
    }
    // the light: brighter for a flash; characters only where it's bright, the faint glow is the wash alone
    const fl = 1.5 * (1 + 1.5 * F.flash);
    const sr = sum[0] * fl, sg = sum[1] * fl, sb = sum[2] * fl, lum = Math.max(sr, sg, sb);
    const keep = smooth(0.16, 0.42, lum);
    // points: a star where it's dark, or a flicker flaring and fading on the bright parts
    const st = C.star, fk = C.flick, i4 = i * 4;
    let pt = st[i4] > 0.0035 ? 0 : (0.25 + 0.6 * st[i4 + 1]) * (0.7 + 0.3 * Math.sin(t * (0.5 + st[i4 + 2]) + 6.28 * st[i4 + 3])) * Math.exp(-lum * 3);
    let pr = STAR[0], pg = STAR[1], pb = STAR[2];
    if (fk[i4] < 0.2) {
      const bl = (0.5 + 0.5 * Math.sin(T * (1.2 + 3 * fk[i4 + 1]) + 6.28 * fk[i4 + 2])) ** 14;
      const p = smooth(0.35, 1.1, lum) * bl * (0.5 + 1.3 * fk[i4 + 3]);
      if (p > pt) {
        pt = p;
        pr = (sr / lum) * 0.65 + 0.35, pg = (sg / lum) * 0.65 + 0.35, pb = (sb / lum) * 0.65 + 0.35;
      }
    }
    const j3 = i * 3, il = lum > 1e-4 ? 1 / lum : 0;
    C.g[i] = lum * keep + POINT * pt;
    C.s[i] = pt;
    // the colour of the cell's character and point
    if (pt > 0) (C.col[j3] = pr), (C.col[j3 + 1] = pg), (C.col[j3 + 2] = pb);
    else if (lum > 1e-4) (C.col[j3] = sr * il), (C.col[j3 + 1] = sg * il), (C.col[j3 + 2] = sb * il);
    else (C.col[j3] = LO[0]), (C.col[j3 + 1] = LO[1]), (C.col[j3 + 2] = LO[2]);
    // the wash: the glow of the light, and the night sky behind, lighter towards the horizon
    const hz = Math.exp(-dy / 0.3);
    C.wash[j3] = ((1 - Math.exp(-1.4 * sr)) * 0.42 + 0.004) * 1.25 + SET.sky[0] + SET.horizon[0] * hz;
    C.wash[j3 + 1] = ((1 - Math.exp(-1.4 * sg)) * 0.42 + 0.012) * 1.25 + SET.sky[1] + SET.horizon[1] * hz;
    C.wash[j3 + 2] = ((1 - Math.exp(-1.4 * sb)) * 0.42 + 0.02) * 1.25 + SET.sky[2] + SET.horizon[2] * hz;
  }
}

// ---- the GPU renderer ----
const f1 = (v) => v.toFixed(5);
const v3 = (a) => `vec3(${a.map(f1).join(", ")})`;
const LIGHT_FS = `#version 300 es
precision highp float;
uniform vec2 uCell, uRes; // CSS px
uniform float uT, uTf, uFlash;
uniform vec2 uRib[7];
uniform vec4 uMsg[${MAX_MSG}]; // a message: its colour, where its front is
uniform float uMsgK[${MAX_MSG}]; // how much of it is left (0: none)
uniform vec4 uLamp[${MAX_LAMPS}]; // a waiting app's streak: on the ground (x, z)
uniform vec4 uLampC[${MAX_LAMPS}]; // its colour, how lit (0: none)
layout(location = 0) out vec4 o0; // light for the glyph, the point, far
layout(location = 1) out vec4 o1; // the wash
layout(location = 2) out vec4 o2; // the light's colour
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
}
float ribU;
float ribbon(vec2 f) {
  float best = 1e9, acc = 0.0;
  ribU = 0.0;
  vec2 a = uRib[0];
  for (int k = 1; k < 7; k++) {
    vec2 b = uRib[k], e = b - a;
    float L = length(e), h = clamp(dot(f - a, e) / (L * L), 0.0, 1.0);
    float d = length(f - a - e * h);
    if (d < best) { best = d; ribU = acc + h * L; }
    acc += L;
    a = b;
  }
  return best;
}
void main() {
  ivec2 c = ivec2(gl_FragCoord.xy);
  vec2 px = (vec2(c) + 0.5) * uCell;
  vec2 p = (px - 0.5 * uRes) / uRes.y;
  vec3 dir = normalize(vec3(p.x * ${f1(FOVK)}, ${f1(FWD[1])} - p.y * ${f1(FOVK * UP[1])}, ${f1(FWD[2])} - p.y * ${f1(FOVK * UP[2])}));
  float T = uTf;
  vec3 LO = ${v3(SET.low)}, HI = ${v3(SET.high)}, FO = ${v3(SET.fold)};
  vec3 sum = vec3(0.0);
  float t0 = ${f1(LOW)} / dir.y, t1 = min(${f1(HIGH)} / dir.y, ${f1(FAR)});
  if (t0 < ${f1(FAR)}) {
    float dt = (t1 - t0) / ${STEPS}.0, jit = hash3(c.x, c.y, 51);
    for (int k = 0; k < ${STEPS}; k++) {
      vec3 P = dir * (t0 + (float(k) + jit) * dt);
      float alt = P.y - ${f1(LOW)};
      float base = smoothstep(0.0, 0.12, alt);
      vec2 f = ${RIBBON} == 1 ? P.xz : vec2(${f1(CA)} * P.x - ${f1(SA)} * P.z, ${f1(SA)} * P.x + ${f1(CA)} * P.z);
      f += vec2(0.35 * sin(f.y * 0.5 + T * 0.05), 0.35 * sin(f.x * 0.45 - T * 0.04)); // the curtains bend
      for (int s = 0; s < ${NS}; s++) {
        if (${RIBBON} == 1 && s > 0) break;
        float fs = float(s), dzs, u, w;
        if (${RIBBON} == 1) {
          dzs = ribbon(f);
          u = ribU * 1.4;
          w = (0.22 + 0.2 * n1(f.x * 0.6, 20)) * (0.25 + 0.35 * length(f));
        } else {
          // sheet s: a folding line, the folds travelling along it
          float line = -0.4 + 1.5 * fs + 0.35 * fs * fs + 0.6 * sin(f.x * 0.45 - T * 0.08 + fs * 1.9) + 0.25 * sin(f.x * 1.2 + T * 0.12 + fs * 3.7);
          dzs = f.y - line;
          if (abs(dzs) > 0.9) continue; // past any sheet's reach
          u = f.x;
          w = 0.22 + 0.2 * n1(f.x * 0.6 + fs * 7.0, 20 + s);
        }
        float body = exp(-(dzs * dzs) / (w * w));
        if (body < 0.01) continue;
        // streaks: brighter and dimmer rays side by side, drifting along the curtain and flickering
        float str = 0.45 + 0.55 * n1(u * 5.0 - T * 0.35 * (fs - 1.5) + fs * 13.0, 30 + s);
        str *= 0.7 + 0.3 * n1(u * 17.0 + T * 0.7 + fs * 3.0, 34);
        // brighter stretches flowing along it (the ribbon stays whole)
        float along = ${RIBBON} == 1 ? 0.45 + 0.55 * smoothstep(0.3, 0.8, n1(u * 0.3 - T * 0.1, 40)) : 0.3 + 0.7 * smoothstep(0.2, 0.7, n1(u * 0.3 - T * 0.1 + fs * 4.0, 40 + s));
        // a soft, ragged lower edge, fading upwards (the ribbon short, so it traces its S)
        float ha = alt - 0.35 * n1(u * 0.7 - T * 0.05 + fs * 5.0, 50 + s);
        float prof = smoothstep(0.0, 0.3, ha) * exp(-alt / ((${RIBBON} == 1 ? 0.4 : 1.0) * (1.0 + 1.2 * str))) * (1.0 + exp(-max(ha, 0.0) / 0.3));
        vec3 col;
        if (${RIBBON} == 1) col = mix(LO, HI, 0.6 * smoothstep(1.5, 4.0, alt));
        else {
          col = mix(LO, HI, smoothstep(1.0, 3.4, alt));
          col = mix(col, FO, clamp((s == 1 ? 0.95 : 0.1) * exp(-alt / 1.2) * smoothstep(0.45, 0.85, along), 0.0, 1.0));
        }
        float I = body * str * along * prof;
        if (${RIBBON} == 1) I *= clamp(2.2 / (1.0 + 0.35 * length(f)), 0.45, 2.0); // even it out along the S
        // messages: a wave of the app's colour flowing along, its colour left behind to fade
        for (int j = 0; j < ${MAX_MSG}; j++) {
          float mk = uMsgK[j];
          if (mk <= 0.0) continue;
          float q = (u - uMsg[j].w) / 1.4, front = exp(-q * q) * mk;
          col = mix(col, uMsg[j].rgb, clamp(1.3 * front + 0.22 * mk * smoothstep(1.5, -1.5, q * 1.4), 0.0, 1.0));
          I *= 1.0 + 1.2 * front;
        }
        sum += col * (I * dt * ${f1(GAIN)});
      }
      // waiting apps: a streak of rays each, standing on a spot of its own
      for (int j = 0; j < ${MAX_LAMPS}; j++) {
        float lit = uLampC[j].a;
        if (lit <= 0.0) continue;
        vec2 e = P.xz - uLamp[j].xy;
        float d2 = dot(e, e);
        if (d2 > 0.06) continue;
        sum += uLampC[j].rgb * (exp(-d2 / 0.005) * lit * base * exp(-alt / 1.6) * dt * ${f1(LGAIN)});
      }
    }
  }
  // the light: brighter for a flash; characters only where it's bright, the faint glow is the wash alone
  vec3 sc = sum * (1.5 * (1.0 + 1.5 * uFlash));
  float lum = max(sc.r, max(sc.g, sc.b));
  float keep = smoothstep(0.16, 0.42, lum);
  // points: a star where it's dark, or a flicker flaring and fading on the bright parts
  float pt = hash3(c.x, c.y, 41) > 0.0035 ? 0.0 : (0.25 + 0.6 * hash3(c.x, c.y, 42)) * (0.7 + 0.3 * sin(uT * (0.5 + hash3(c.x, c.y, 43)) + 6.28 * hash3(c.x, c.y, 44))) * exp(-lum * 3.0);
  vec3 pc = ${v3(STAR)};
  if (hash3(c.x, c.y, 61) < 0.2) {
    float bl = pow(0.5 + 0.5 * sin(T * (1.2 + 3.0 * hash3(c.x, c.y, 62)) + 6.28 * hash3(c.x, c.y, 63)), 14.0);
    float q = smoothstep(0.35, 1.1, lum) * bl * (0.5 + 1.3 * hash3(c.x, c.y, 64));
    if (q > pt) { pt = q; pc = sc / lum * 0.65 + 0.35; }
  }
  vec3 col = pt > 0.0 ? pc : lum > 1e-4 ? sc / lum : LO;
  float hz = exp(-dir.y / 0.3);
  o0 = vec4(lum * keep + ${f1(POINT)} * pt, pt, 0.6, 1.0);
  o1 = vec4(((1.0 - exp(-1.4 * sc)) * 0.42 + vec3(0.004, 0.012, 0.02)) * 1.25 + ${v3(SET.sky)} + ${v3(SET.horizon)} * hz, 1.0);
  o2 = vec4(col, 1.0);
}`;

// The bloom of a point `s` bright, `far` (0 near, 1 far off), at offset r (CSS
// px) from its cell's centre: a round glow and a thin cross, faded out before
// the edge of the cells looked at so none is cut off square. bloomAt() below
// is the same in JS. (Shimmer's.)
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
  // the cell's character: . : ; + * # @ by brightness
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
    console.warn("afterglow: GPU aurora unavailable, using the CPU:", e.message);
    return null;
  }
  const vao = gl.createVertexArray();
  const atlas = gl.createTexture();
  let g = null;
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
      gl.uniform1f(u.uTf, F.T);
      gl.uniform1f(u.uFlash, F.flash);
      if (u["uRib[0]"]) gl.uniform2fv(u["uRib[0]"], F.rib);
      if (u["uMsg[0]"]) gl.uniform4fv(u["uMsg[0]"], F.msg);
      if (u["uMsgK[0]"]) gl.uniform1fv(u["uMsgK[0]"], F.msgK);
      lampU.fill(0), lampCU.fill(0);
      lamps.forEach((l, j) => {
        lampU.set([l.x, l.z, 0, 0], j * 4);
        lampCU.set([l.col[0], l.col[1], l.col[2], l.lit], j * 4);
      });
      if (u["uLamp[0]"]) gl.uniform4fv(u["uLamp[0]"], lampU);
      if (u["uLampC[0]"]) gl.uniform4fv(u["uLampC[0]"], lampCU);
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

// ---- the CPU renderer (shimmer's) ----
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
            const size = bloomSize(s, 0.6, ch);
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
const LABEL = "The northern lights overhead: wide curtains of green and violet light streaming up the sky, drawn in glowing characters.";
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
  const fontPx = Math.max(6, Math.min(11, H / 110));
  const font = `700 ${fontPx}px "JetBrains Mono", ui-monospace, Menlo, Consolas, monospace`;
  measure.font = font;
  const cw = wholePx(measure.measureText("M").width, dpr), ch = wholePx(fontPx * 1.02, dpr);
  dims = { W, H, dpr, cw, ch, cols: Math.ceil(W / cw), rows: Math.ceil(H / ch), fontPx, font };
  R.resize();
}

const start = performance.now();
let lastMs = 0;
let frozen = null; // ?debug: __auroraStep(t) holds the picture at t
function render(now) {
  setFrame(frozen != null ? frozen : STILL ? STILL_AT : reduced ? 20 : (now - start) / 1000 + num("at", 20, 0, 1e6));
  const t0 = performance.now();
  R.draw();
  lastMs = performance.now() - t0;
}

if (params.has("debug")) {
  // counts and the time the last frame took here (on the GPU: only the calls, not the drawing)
  window.__aurora = () => ({ renderer: document.documentElement.dataset.renderer, cells: dims.cols * dims.rows, frameMs: +lastMs.toFixed(2), tablesMs: +tablesMs.toFixed(2), lamps: lamps.map((l) => ({ source: l.source, foot: l.a.map(Math.round), top: l.b.map(Math.round), lit: +l.lit.toFixed(2) })) });
  window.__auroraStep = (t) => ((frozen = t), setFrame(t), R.draw()); // null: run again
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
  // version marches every cell in JS, so it runs slower
  const rate = document.documentElement.dataset.renderer === "gpu" ? 20 : 8;
  paceFrames(reduced ? 1 : preview ? 8 : Math.min(rate, num("fps", rate, 6, 60)), render);
}
