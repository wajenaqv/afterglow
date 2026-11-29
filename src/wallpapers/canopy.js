// Canopy: looking up through a forest canopy at the sun. Leaves in three
// layers (far crowns in the haze, the middle leaves, a few big near ones) sway
// in the wind; the sun shines through a gap in them, and beams of light come
// through the gaps into the mist. A bird glides across the sun now and then
// and cuts the beams off as it passes; dust glints in the shafts; a leaf falls.
// After a look made by ASCII Lab (an offline ray-traced bird in a canopy),
// read for the idea only: this is 2D light, nothing ray traced.
//
// The leaves are drawn once per screen size into a mask (one byte per layer
// per point: individual pointed leaves stamped in clusters for the middle and
// near layers, soft noise crowns for the far one). Everything else is worked
// out each frame from that mask, moved by the wind:
//   beams   light leaves the sun in every direction; walking outward along
//           each direction, the leaves and the bird dim it. A table of
//           direction x distance (NA x NR). What gets through a gap keeps
//           going as a shaft, lighting the mist behind it.
//   cells   per character cell: the sky and sun through three leaf layers,
//           the waiting apps' lit leaves, falling leaves and the bird, then
//           the beams in the drifting mist; a character by brightness, the
//           colour carrying the light, a faint glow behind (nightscene wash).
//   dust    specks on a drifting grid (no list to keep), lit only in a beam.
//
// One piece of maths, twice: the JS below (the CPU renderer, which also
// builds the beam table) and the GLSL (the GPU renderer: the beam table in its
// own pass, then the cells). Keep them in step; compare with ?render=cpu.
//
// Reactions: a message sends a bird across the sun and the beams and the
// sun's glow take the app's colour, fading over its afterglow; each waiting app
// lights a leaf near the gap in its colour, breathing (rest the cursor on it
// 0.8 s: seen, and it drifts down); a flash brightens the beams.
//
// Options: ?tint=natural|warm|cool|grey|green ?lanterns=beam|leaf|firefly
// (how waiting apps show) ?demo (three waiting apps, for stills)

import { params, hash, HOVER, STILL, seeded, onReaction, pointer } from "./common.js";
import { CANOPY } from "./palettes.js";
import { setPalette, startScene, reduced } from "./nightscene.js";
import { trackApps, now as realNow } from "./waiting.js";
import { watchSeen } from "./techy.js";
import { compile, QUAD_VS } from "./glyph-atlas.js";

const P = CANOPY[params.get("tint")] ?? CANOPY.natural;
const TAU = Math.PI * 2;
const SUN_R = 0.018;
const NA = 512, NR = 128; // the beam table: directions x distances
// Only the leaves round the sun cut its light into shafts (the canopy between
// you and the sun); past that the shafts carry on through open air, lit mist.
// Dimming along the whole way made the light fade evenly: no shafts.
const ROCC = 0.22;
const TWRAP = 2400; // scene time wraps (float precision in the shaders)
// How a waiting app shows (?lanterns=): beam (the default, owner's pick) = one
// of the sunbeams takes its colour; leaf = a leaf near the gap lit in its
// colour; firefly = a firefly drifting and blinking there
const STYLE = ["leaf", "firefly", "beam"].includes(params.get("lanterns")) ? params.get("lanterns") : "beam";
// glow shape for leaf / firefly: core radius and strength, halo radius and strength
const GLOW = STYLE === "firefly" ? [0.0065, 3.2, 0.025, 0.5] : [0.016, 1.4, 0.035, 0.25];
const BEAM_W = 0.045; // a tinted beam's half width, radians

// far, middle, near. gap: the opening round the sun; sway/rustle: wind
const LAYERS = [
  { seed: 11, scale: 3.4, bias: 0.0, gap: 0.14, soft: 0.04, sway: 0.004, rustle: 0, haze: 0.3, lit: 0.15, frame: 0.1 },
  { seed: 23, scale: 2.3, bias: -0.02, gap: 0.07, sway: 0.01, rustle: 0.005, haze: 0.2, lit: 0.8, frame: 0.16, leaves: 22, clusters: 190, rc: 0.045, leaf: 0.017 },
  { seed: 37, scale: 1.5, bias: -0.06, gap: 0.45, sway: 0.018, rustle: 0.007, haze: 0, lit: 0.45, frame: 0.3, leaves: 34, clusters: 40, rc: 0.11, leaf: 0.042 },
];
// branches: polylines of (share of width, share of height, thickness in screen heights)
const BRANCHES = [
  [],
  [
    [[0.94, 1.05, 0.034], [0.925, 0.6, 0.026], [0.915, 0.2, 0.02], [0.92, -0.05, 0.016]],
    [[0.92, 0.45, 0.014], [0.84, 0.4, 0.01], [0.77, 0.43, 0.007], [0.71, 0.41, 0.004]],
    [[0.8, 0.18, 0.006], [0.72, 0.27, 0.004], [0.665, 0.3, 0.0025], [0.63, 0.29, 0.0015]],
    [[0.3, 1.05, 0.02], [0.31, 0.7, 0.014], [0.29, 0.45, 0.01]],
  ],
  [
    [[1.05, 0.08, 0.03], [0.86, 0.14, 0.022], [0.76, 0.1, 0.014], [0.68, 0.0, 0.01]],
    [[1.05, 0.86, 0.028], [0.9, 0.8, 0.02], [0.82, 0.7, 0.012]],
  ],
];

// ---- small maths (the GLSL twins are below) ----
const clamp = (x, a = 0, b = 1) => (x < a ? a : x > b ? b : x);
const ss = (a, b, x) => {
  const t = clamp((x - a) / (b - a));
  return t * t * (3 - 2 * t);
};
function vn(x, y, s) {
  const i = Math.floor(x), j = Math.floor(y), fx = x - i, fy = y - j;
  const u = fx * fx * (3 - 2 * fx), v = fy * fy * (3 - 2 * fy);
  const a = hash(i, j, s), b = hash(i + 1, j, s), c = hash(i, j + 1, s), d = hash(i + 1, j + 1, s);
  return a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v;
}
function fbm(x, y, s, oct) {
  let t = 0, a = 0.5, f = 1, n = 0;
  for (let k = 0; k < oct; k++) {
    t += a * vn(x * f, y * f, s + k * 17);
    n += a;
    a *= 0.5;
    f *= 2.03;
  }
  return t / n;
}

// ---- the scene's size and the leaf mask ----
let A = 16 / 9, SX = 0.6 * A, SY = 0.36, RMAX = 1.3;
let MW = 0, MH = 0;
let MASK = [null, null, null]; // Uint8Array per layer, MW x MH, row 0 at the top
let maskDirty = true;
let SPOTS = []; // where waiting apps' lit leaves go: [x, y]

function segDist(px, py, ax, ay, bx, by) {
  const vx = bx - ax, vy = by - ay, wx = px - ax, wy = py - ay;
  const t = clamp((wx * vx + wy * vy) / (vx * vx + vy * vy));
  return [Math.hypot(wx - vx * t, wy - vy * t), t];
}
// where foliage grows: away from the sun, more overhead and towards the sides
function density(L, X, Y) {
  const open = Math.exp(-((Math.hypot((X - SX) * 0.85, Y - SY) / L.gap) ** 2));
  const edge = Math.hypot((X / A - 0.6) * 1.2, Y - 0.4);
  return fbm(X * L.scale, Y * L.scale, L.seed, 3) + L.bias + L.frame * (edge - 0.35) + 0.12 * (0.5 - Y) - 0.7 * open;
}
function buildMasks() {
  MH = 360;
  MW = Math.round(MH * A);
  const toX = (x) => (x / (MW - 1)) * A, toY = (y) => y / (MH - 1);
  const px = 1 / (MH - 1);
  MASK = LAYERS.map((L, li) => {
    const m = new Float32Array(MW * MH);
    if (!L.leaves) {
      // far: soft hazy crowns
      for (let y = 0; y < MH; y++)
        for (let x = 0; x < MW; x++) {
          const X = toX(x), Y = toY(y);
          const v = density(L, X, Y) * 0.7 + fbm(X * L.scale * 5, Y * L.scale * 5, L.seed + 5, 3) * 0.3 + 0.02;
          m[y * MW + x] = ss(0.5 - L.soft, 0.5 + L.soft, v) * (1 - 0.4 * ss(0.6, 0.68, fbm(X * L.scale * 11, Y * L.scale * 11, L.seed + 9, 2)));
        }
    } else {
      const R = seeded(L.seed * 7919);
      // one leaf: a pointed oval from its stalk at (cx, cy) along ang
      const leaf = (cx, cy, ang, len, wid) => {
        const ca = Math.cos(ang), sa = Math.sin(ang);
        const x0 = Math.max(0, Math.floor(((cx - len) / A) * (MW - 1))), x1 = Math.min(MW - 1, Math.ceil(((cx + len) / A) * (MW - 1)));
        const y0 = Math.max(0, Math.floor((cy - len) * (MH - 1))), y1 = Math.min(MH - 1, Math.ceil((cy + len) * (MH - 1)));
        for (let y = y0; y <= y1; y++)
          for (let x = x0; x <= x1; x++) {
            const dx = toX(x) - cx, dy = toY(y) - cy;
            const u = dx * ca + dy * sa, v = -dx * sa + dy * ca;
            if (u < -px || u > len + px) continue;
            const hw = wid * 0.5 * Math.pow(Math.max(0, Math.sin(Math.PI * clamp(u / len))), 0.7);
            const c = ss(-px * 0.8, px * 0.8, hw - Math.abs(v)), o = y * MW + x;
            if (c > m[o]) m[o] = c;
          }
      };
      const cluster = (X, Y, rc) => {
        for (let k = 0; k < L.leaves; k++) {
          const a = R() * TAU, r = rc * Math.sqrt(R());
          let ang = a + (R() - 0.5) * 0.9;
          ang = Math.atan2(Math.sin(ang) + 0.55, Math.cos(ang)); // leaves point out from the twig and droop
          const len = L.leaf * (0.65 + 0.7 * R());
          leaf(X + Math.cos(a) * r, Y + Math.sin(a) * r * 0.75, ang, len, len * (0.36 + 0.14 * R()));
        }
      };
      const want = Math.round((L.clusters * A) / (16 / 9));
      for (let k = 0, placed = 0; k < want * 12 && placed < want; k++) {
        const X = R() * (A + 0.1) - 0.05, Y = R() * 1.1 - 0.05;
        if (R() > ss(0.42, 0.62, density(L, X, Y))) continue;
        cluster(X, Y, L.rc * (0.6 + 0.8 * R()));
        placed++;
      }
      for (const line of BRANCHES[li])
        for (let k = 1; k < line.length; k++) {
          const a = line[k - 1], b = line[k];
          for (let s = 0; s < 3; s++) {
            const t = R();
            cluster((a[0] + (b[0] - a[0]) * t) * A, a[1] + (b[1] - a[1]) * t, L.rc * 0.6);
          }
        }
    }
    // branches
    const pxw = 1.2 / MH;
    for (const line of BRANCHES[li])
      for (let k = 0; k + 1 < line.length; k++) {
        const a = line[k], b = line[k + 1];
        const ax = a[0] * A, ay = a[1], bx = b[0] * A, by = b[1], r = Math.max(a[2], b[2]);
        const x0 = Math.max(0, Math.floor(((Math.min(ax, bx) - r) / A) * (MW - 1))), x1 = Math.min(MW - 1, Math.ceil(((Math.max(ax, bx) + r) / A) * (MW - 1)));
        const y0 = Math.max(0, Math.floor((Math.min(ay, by) - r) * (MH - 1))), y1 = Math.min(MH - 1, Math.ceil((Math.max(ay, by) + r) * (MH - 1)));
        for (let y = y0; y <= y1; y++)
          for (let x = x0; x <= x1; x++) {
            const [dd, t] = segDist(toX(x), toY(y), ax, ay, bx, by);
            const w = a[2] + (b[2] - a[2]) * t, o = y * MW + x;
            const c = ss(w * 0.5 + pxw, w * 0.5 - pxw, dd);
            if (c > m[o]) m[o] = c;
          }
      }
    // to bytes: the GPU gets exactly these values
    const out = new Uint8Array(MW * MH);
    for (let i = 0; i < out.length; i++) out[i] = Math.round(clamp(m[i]) * 255);
    return out;
  });
  maskDirty = true;
}
function maskAt(i, X, Y) {
  const fx = clamp(X / A) * (MW - 1), fy = clamp(Y) * (MH - 1);
  const x0 = Math.min(MW - 2, Math.floor(fx)), y0 = Math.min(MH - 2, Math.floor(fy)), tx = fx - x0, ty = fy - y0;
  const m = MASK[i], o = y0 * MW + x0;
  const a = m[o] + (m[o + 1] - m[o]) * tx, b = m[o + MW] + (m[o + MW + 1] - m[o + MW]) * tx;
  return (a + (b - a) * ty) / 255;
}
// spots for the waiting apps: on middle leaves round the gap, well apart
function pickSpots() {
  const R = seeded(77);
  const cand = [];
  for (let k = 0; k < 3000 && cand.length < 300; k++) {
    const ang = R() * TAU, r = 0.13 + R() * 0.22;
    const x = SX + (Math.cos(ang) * r) / 0.85, y = SY + Math.sin(ang) * r;
    if (x < 0.25 * A || x > 0.96 * A || y < 0.06 || y > 0.92) continue;
    if (maskAt(1, x, y) < 0.8 || maskAt(2, x, y) > 0.25) continue;
    cand.push([x, y]);
  }
  SPOTS = [];
  if (!cand.length) cand.push([SX + 0.15, SY + 0.12]);
  let first = cand[0];
  for (const c of cand) if (Math.hypot(c[0] - SX - 0.15, c[1] - SY - 0.1) < Math.hypot(first[0] - SX - 0.15, first[1] - SY - 0.1)) first = c;
  SPOTS.push(first);
  while (SPOTS.length < 8) {
    let best = cand[0], bd = -1;
    for (const c of cand) {
      const d = Math.min(...SPOTS.map((s) => Math.hypot(s[0] - c[0], s[1] - c[1])));
      if (d > bd) (bd = d), (best = c);
    }
    SPOTS.push(best);
  }
}

// the beam style's directions: where the leaves round the sun let most light
// through (no wind), well apart
let ANGLES = [];
function pickAngles() {
  const cand = [];
  for (let a = 0; a < 180; a++) {
    const th = (a / 180) * TAU - Math.PI, c = Math.cos(th), s = Math.sin(th);
    let cum = 1, prev = 0;
    for (let k = 0; k < 40; k++) {
      const r = ROCC * ((k + 1) / 40);
      const X = SX + c * r, Y = SY + s * r;
      const t = X < 0 || X > A || Y < 0 || Y > 1 ? 1 : (1 - 0.3 * maskAt(0, X, Y)) * (1 - 0.9 * maskAt(1, X, Y));
      cum *= Math.pow(t, (r - prev) / 0.018);
      prev = r;
    }
    // prefer beams that stay on the screen a good way
    const reach = Math.min(c > 0 ? (A - SX) / c : c < 0 ? -SX / c : 9, s > 0 ? (1 - SY) / s : s < 0 ? -SY / s : 9);
    cand.push({ th, v: cum * Math.min(1, reach / 0.5) });
  }
  cand.sort((a, b) => b.v - a.v);
  ANGLES = [];
  for (const c of cand) {
    if (ANGLES.every((t) => Math.abs(Math.atan2(Math.sin(t - c.th), Math.cos(t - c.th))) > 0.32)) ANGLES.push(c.th);
    if (ANGLES.length === 8) break;
  }
  while (ANGLES.length < 8) ANGLES.push((ANGLES.length / 8) * TAU - Math.PI);
}

// ---- per-frame state (shared by both renderers) ----
let T = 0; // scene time, wrapped
let gust = 0.6;
let sunVis = 1;
let flash = 0;
let pulseC = [0, 0, 0], pulseA = 0;
let moteOX = 0, moteOY = 0;
const bird = { on: false, x: 0, y: 0, size: 0.16, span: 1, fx: -1, fy: 0, rim: P.rim };
const GLOWS = []; // waiting apps this frame: { x, y, th, k, colour }
const FALL = []; // falling leaves: { x, y, size, ang, flip, spin, fall, ph }

function maskW(i, X, Y) {
  const L = LAYERS[i];
  const wave = Math.sin(T * 0.9 - X * 2.4 + i) * 0.6 + Math.sin(T * 0.53 - X * 1.3 + Y * 0.9 + i * 2) * 0.4;
  let ox = L.sway * gust * wave, oy = L.sway * 0.4 * gust * Math.sin(T * 0.7 - X * 1.7 + Y + i);
  if (L.rustle) {
    const rs = L.rustle * gust;
    ox += rs * (vn(X * 38 + T * 1.6, Y * 38, 300 + i) - 0.5);
    oy += rs * (vn(X * 38, Y * 38 + T * 1.8, 400 + i) - 0.5);
  }
  return maskAt(i, X + ox, Y + oy);
}
// the bird's cover at (X, Y); pw = a pixel (or cell) in screen heights
function birdAt(X, Y, pw) {
  const rx = X - bird.x, ry = Y - bird.y;
  const a = (rx * bird.fx + ry * bird.fy) / bird.size, b = (-rx * bird.fy + ry * bird.fx) / bird.size;
  if (a > 0.4 || a < -0.5 || Math.abs(b) > 0.7) return 0;
  const e = pw / bird.size;
  let c = ss(1 + e / 0.055, 1 - e / 0.055, Math.hypot(a / 0.2, b / 0.055));
  const hs = 0.62 * bird.span, ab = Math.abs(b);
  if (ab < hs) {
    const r = ab / hs;
    const lead = 0.07 - 0.16 * Math.pow(r, 1.6);
    const chord = 0.24 * Math.pow(Math.max(0, 1 - Math.pow(r, 1.8)), 0.6) + 0.012;
    c = Math.max(c, ss(-e, e, Math.min(lead - a, a - (lead - chord), hs - ab)));
  }
  if (a < -0.12 && a > -0.34) c = Math.max(c, ss(-e, e, Math.min(0.03 + (-0.12 - a) * 0.3 - ab, a + 0.34)));
  return c;
}
// what dims a beam: the far crowns partly (they are in the haze), the middle leaves, the bird
function blocks(X, Y) {
  if (X < 0 || X > A || Y < 0 || Y > 1) return 1;
  let t = (1 - 0.3 * maskW(0, X, Y)) * (1 - 0.9 * maskW(1, X, Y));
  if (bird.on) t *= 1 - birdAt(X, Y, 0.004);
  return t;
}
// the CPU's beam table (the GPU builds its own in a pass)
const BEAM = new Float32Array(NA * NR);
const RK = new Float32Array(NR);
function buildBeams() {
  for (let k = 0; k < NR; k++) RK[k] = RMAX * Math.pow(k / (NR - 1), 1.5);
  for (let a = 0; a < NA; a++) {
    const th = (a / NA) * TAU - Math.PI, c = Math.cos(th), s = Math.sin(th);
    let cum = 1, prev = 0;
    for (let k = 0; k < NR; k++) {
      const r = RK[k];
      // leaves dim a beam by how far it travels through them, not how many samples land on them
      if (r > SUN_R && r < ROCC && cum > 0.002) cum *= Math.pow(blocks(SX + c * r, SY + s * r), (r - prev) / 0.018);
      prev = r;
      BEAM[a * NR + k] = cum;
    }
  }
}
function beamAt(X, Y) {
  const dx = X - SX, dy = Y - SY, d = Math.hypot(dx, dy);
  const fa = ((Math.atan2(dy, dx) + Math.PI) / TAU) * NA;
  const fr = Math.min(NR - 1.001, (NR - 1) * Math.pow(Math.min(1, d / RMAX), 1 / 1.5));
  const af = Math.floor(fa), a0 = ((af % NA) + NA) % NA, a1 = (a0 + 1) % NA, ta = fa - af;
  const k0 = Math.floor(fr), tk = fr - k0;
  const b0 = BEAM[a0 * NR + k0] + (BEAM[a0 * NR + k0 + 1] - BEAM[a0 * NR + k0]) * tk;
  const b1 = BEAM[a1 * NR + k0] + (BEAM[a1 * NR + k0 + 1] - BEAM[a1 * NR + k0]) * tk;
  return b0 + (b1 - b0) * ta;
}

// ---- reactions ----
const apps = trackApps({
  onSeen: (a) => {
    const s = SPOTS[a.i % SPOTS.length];
    const [x, y] = where(a.i, realNow());
    if (s) dropping.push({ x, y, th: ANGLES[a.i % 8], colour: a.colour, t0: realNow() });
  },
});
const dropping = []; // seen lit leaves drifting down
let pulse = null; // { colour, tc (real s), tau }
const BIRD = { t0: -1e9, dur: 7.5, L: 2.4, colour: null };
let nextBird = realNow() + 6 + Math.random() * 4;
const birdFlying = () => realNow() - BIRD.t0 < BIRD.dur;
function launchBird(colour = null) {
  BIRD.L = (Math.max(SX, A - SX) + 0.3) / 0.46;
  BIRD.dur = (7.5 * BIRD.L) / 2.4;
  BIRD.t0 = realNow();
  BIRD.colour = colour;
  nextBird = realNow() + BIRD.dur + 10 + Math.random() * 12;
}
// a message: a bird in the app's colour crosses the sun; the light takes the colour as it passes
onReaction((r) => {
  if (r.type !== "pulse" || !Array.isArray(r.colour)) return;
  const colour = r.colour.map((v) => v / 255);
  const tau = Math.max(2, r.afterglow ?? 6);
  if (!reduced && !STILL) {
    launchBird(colour);
    pulse = { colour, tc: realNow() + BIRD.dur * 0.5, tau };
  } else pulse = { colour, tc: realNow(), tau };
});

// ---- each frame ----
let lastT = null;
function newLeaf(R = Math.random, y = -0.05) {
  return { x: (0.3 + 0.7 * R()) * A, y, size: 0.012 + 0.01 * R(), ang: R() * 6, flip: R() * 6, spin: 1.5 + 2.5 * R(), fall: 0.018 + 0.02 * R(), ph: R() * 6 };
}
// where waiting app number i shows (leaf, firefly), at real time rn
function where(i, rn) {
  const s = SPOTS[i % SPOTS.length] ?? [-9, -9];
  if (STYLE !== "firefly") return s;
  return [s[0] + 0.012 * Math.sin(rn * 0.7 + i * 2.1) + 0.006 * Math.sin(rn * 1.9 + i), s[1] + 0.01 * Math.sin(rn * 0.9 + i * 1.3)];
}
// the point to rest the cursor on: a beam's is wherever along it the cursor is
function hoverPoint(i, rn) {
  if (STYLE !== "beam") return where(i, rn);
  if (!pointer.on || !dims) return [-9, -9];
  const th = ANGLES[i % 8], c = Math.cos(th), s = Math.sin(th);
  const along = clamp((pointer.x / dims.H - SX) * c + (pointer.y / dims.H - SY) * s, 0.12, 1.5);
  return [SX + c * along, SY + s * along];
}
function step(t) {
  const dt = lastT == null ? 0 : clamp(t - lastT, 0, 0.2);
  lastT = t;
  T = t % TWRAP;
  const rn = realNow();
  gust = 0.35 + 0.95 * ss(0.3, 0.8, vn(T * 0.11, 3.3, 5));
  // dust drifts with the wind (wrapped: the grid repeats every 50 screen heights)
  moteOX = (moteOX + (0.003 + 0.012 * gust) * dt) % 50;
  moteOY = (moteOY + 0.0015 * dt) % 50;
  // falling leaves
  if (!FALL.length) {
    const R = seeded(4242);
    for (let k = 0; k < 5; k++) FALL.push(newLeaf(R, R() * 1.1 - 0.1));
  }
  FALL.forEach((f, k) => {
    f.y += f.fall * dt;
    f.x += (Math.sin(T * 0.8 + f.ph) * 0.025 + 0.012 * gust) * dt;
    f.flip += f.spin * dt;
    f.ang += 0.6 * Math.sin(T * 0.9 + f.ph) * dt;
    if (f.y > 1.05 || f.x > A + 0.05) FALL[k] = newLeaf();
  });
  // the bird
  if (!reduced && !STILL && !birdFlying() && rn > nextBird) launchBird();
  bird.on = !STILL && birdFlying();
  if (bird.on) {
    const u = (rn - BIRD.t0) / BIRD.dur, s = u - 0.5, L = BIRD.L;
    const fx = -0.96, fy = 0.28, bend = 0.3 * s * s; // a gentle curve, through the sun at s = 0
    bird.x = SX + fx * s * L - fy * bend;
    bird.y = SY + 0.008 + fy * s * L + fx * bend;
    const flap = ss(0.38, 0.3, u) + ss(0.72, 0.82, u); // flaps coming in and going out, glides over the sun
    bird.span = 1 - 0.5 * flap * (0.5 + 0.5 * Math.sin(rn * 15));
    bird.size = 0.16 + 0.06 * u;
    const hx = fx - (fy * 0.6 * s) / L, hy = fy + (fx * 0.6 * s) / L, hl = Math.hypot(hx, hy);
    bird.fx = hx / hl;
    bird.fy = hy / hl;
    bird.rim = BIRD.colour ?? P.rim;
  }
  // how much of the sun shows (leaves, the bird), and a thin cloud now and then
  let v = 0, n = 0;
  for (let j = -2; j <= 2; j++)
    for (let i = -2; i <= 2; i++) {
      if (i * i + j * j > 4.5) continue;
      const X = SX + i * SUN_R * 0.45, Y = SY + j * SUN_R * 0.45;
      let tr = (1 - maskW(0, X, Y)) * (1 - maskW(1, X, Y)) * (1 - maskW(2, X, Y));
      if (bird.on) tr *= 1 - birdAt(X, Y, 0.004);
      v += tr;
      n++;
    }
  sunVis = (v / n) * (0.55 + 0.45 * ss(0.25, 0.7, vn(T * 0.045, 9.1, 8)));
  // reactions
  flash = apps.flash();
  pulseA = 0;
  if (pulse) {
    const d = rn - pulse.tc;
    if (d > pulse.tau * 3) pulse = null;
    else {
      pulseA = d < 0 ? Math.exp(-((d / 1.4) ** 2)) : Math.exp(-d / (pulse.tau * 0.5));
      pulseC = pulse.colour;
    }
  }
  apps.tidy();
  GLOWS.length = 0;
  for (const a of apps.waiting) {
    const [x, y] = where(a.i, rn);
    let k = apps.lit(a);
    if (STYLE === "firefly") k *= 0.25 + 0.75 * Math.pow(0.5 + 0.5 * Math.sin(rn * 2.2 + a.i * 1.7), 3); // blinking
    GLOWS.push({ x, y, th: ANGLES[a.i % 8], k, colour: a.colour });
  }
  for (let k = dropping.length - 1; k >= 0; k--) {
    const d = dropping[k], s = rn - d.t0;
    if (s > 2.2) dropping.splice(k, 1);
    // seen: a leaf drifts down, a firefly flies off up, a beam fades
    else if (STYLE === "leaf") GLOWS.push({ x: d.x + 0.02 * Math.sin(s * 3), y: d.y + 0.06 * s * s, th: d.th, k: 1 - s / 2.2, colour: d.colour });
    else if (STYLE === "firefly") GLOWS.push({ x: d.x + 0.05 * s * s, y: d.y - 0.08 * s * s, th: d.th, k: 1 - s / 2.2, colour: d.colour });
    else GLOWS.push({ x: d.x, y: d.y, th: d.th, k: 1 - s / 2.2, colour: d.colour });
  }
  GLOWS.splice(8);
  if (HOVER && dims) watchSeen(apps.waiting, (a) => hoverPoint(a.i, rn), dims.H, STYLE === "beam" ? 0.025 : 0.03);
}

// ---- the light at a cell (CPU) ----
const INK = " .,:;-=+*ixoX#%@"; // index 0: blank
const RAMP = INK.slice(1) + "'|/\\"; // the GPU's glyph slots (1-based): INK, the dust's ', the rays' lines
const SLOT_DOT = 1, SLOT_STAR = RAMP.indexOf("*") + 1, SLOT_TICK = RAMP.indexOf("'") + 1;
const SLOT_DASH = RAMP.indexOf("-") + 1, SLOT_BAR = RAMP.indexOf("|") + 1, SLOT_SL = RAMP.indexOf("/") + 1, SLOT_BS = RAMP.indexOf("\\") + 1;
// A cell lit mostly by a beam is drawn as a line pointing back at the sun, so
// the shafts read as rays (brightness alone gave fields of = and -)
let rayShare = 0;
function rayGlyph(X, Y) {
  const dx = X - SX, dy = Y - SY, ax = Math.abs(dx), ay = Math.abs(dy);
  return ay < 0.35 * ax ? "-" : ay > 2.8 * ax ? "|" : dx * dy > 0 ? "\\" : "/";
}
const WASH = 0.12;
const EXPO = 1.05; // overall exposure (the tone map)
const CHAR_GAIN = 2.9; // how fast brightness climbs the character ramp
const MOTE_G = 0.028;
function moteAt(X, Y, cw, ch, bm) {
  const qx = (X - moteOX) / MOTE_G, qy = (Y - moteOY) / MOTE_G;
  const ix = Math.floor(qx), iy = Math.floor(qy);
  const h1 = hash(ix, iy, 61);
  if (h1 > 0.22) return 0;
  const ph = hash(ix, iy, 64);
  const px = ix + 0.15 + 0.7 * hash(ix, iy, 62), py = iy + 0.15 + 0.7 * hash(ix, iy, 63) + 0.25 * Math.sin(T * 0.3 + h1 * 40);
  if (Math.abs((qx - px) * MOTE_G) > cw * 0.5 || Math.abs((qy - py) * MOTE_G) > ch * 0.5) return 0;
  const tw = 0.5 + 0.5 * Math.sin(T * (1.5 + 2 * ph) + ph * 30);
  return bm * sunVis * tw * (0.4 + 0.6 * ph) * 2.2;
}
// The mist changes over half a screen, far wider than a cell: the CPU works it
// out on a coarse grid once a frame and blends (the GPU per cell; same picture)
const MG = 0.04;
let MIST = new Float32Array(0), MGW = 0, MGH = 0;
function buildMist() {
  MGW = Math.ceil(A / MG) + 2;
  MGH = Math.ceil(1 / MG) + 2;
  if (MIST.length !== MGW * MGH) MIST = new Float32Array(MGW * MGH);
  for (let j = 0; j < MGH; j++) for (let i = 0; i < MGW; i++) MIST[j * MGW + i] = 0.1 + 0.9 * fbm(i * MG * 2.2 + T * 0.035, j * MG * 4.5 - T * 0.012, 91, 3);
}
function mistAt(X, Y) {
  const fx = clamp(X / MG, 0, MGW - 1.001), fy = clamp(Y / MG, 0, MGH - 1.001);
  const i = Math.floor(fx), j = Math.floor(fy), tx = fx - i, ty = fy - j, o = j * MGW + i;
  const a = MIST[o] + (MIST[o + 1] - MIST[o]) * tx, b = MIST[o + MGW] + (MIST[o + MGW + 1] - MIST[o + MGW]) * tx;
  return a + (b - a) * ty;
}
// bm: beamAt(X, Y), looked up once per cell
function light(X, Y, pw, bm, out) {
  const d = Math.hypot(X - SX, Y - SY);
  const disk = ss(SUN_R * 1.15, SUN_R * 0.85, d);
  const glow = 0.55 * Math.exp(-d / 0.03) + 0.1 * Math.exp(-d / 0.12);
  const sk = (0.55 + 0.45 * (1 - Y)) * 0.6;
  // a message tints the sun's glow too
  const tr = P.sun[0] + (pulseC[0] - P.sun[0]) * pulseA * 0.7, tg = P.sun[1] + (pulseC[1] - P.sun[1]) * pulseA * 0.7, tb = P.sun[2] + (pulseC[2] - P.sun[2]) * pulseA * 0.7;
  let r = P.sun[0] * disk * 3 + tr * glow + P.sky[0] * sk;
  let g = P.sun[1] * disk * 3 + tg * glow + P.sky[1] * sk;
  let b = P.sun[2] * disk * 3 + tb * glow + P.sky[2] * sk;
  const near = Math.exp(-d / 0.16);
  // nearest first: what's behind a solid leaf needn't be worked out
  const m2 = maskW(2, X, Y), m1 = m2 > 0.995 ? 0 : maskW(1, X, Y), m0 = m2 > 0.995 || m1 > 0.995 ? 0 : maskW(0, X, Y);
  for (let i = 0; i < 3; i++) {
    if (i < 2 && m2 > 0.995) continue;
    if (i === 0 && m1 > 0.995) continue;
    const L = LAYERS[i];
    const m = i === 0 ? m0 : i === 1 ? m1 : m2;
    if (m > 0.001) {
      const lit = L.lit * (near * 0.75 + 4 * m * (1 - m) * near * 1.6);
      const hz = L.haze * (0.45 + 0.9 * Math.exp(-d / 0.35));
      r += (P.leaf[0] + P.lit[0] * lit + P.haze[0] * hz - r) * m;
      g += (P.leaf[1] + P.lit[1] * lit + P.haze[1] * hz - g) * m;
      b += (P.leaf[2] + P.lit[2] * lit + P.haze[2] * hz - b) * m;
    }
    if (i !== 1) continue;
    // waiting apps: a lit leaf or a firefly in the app's colour
    if (STYLE !== "beam")
    for (const l of GLOWS) {
      const dd = Math.hypot(X - l.x, Y - l.y);
      if (dd > 0.09) continue;
      const k = l.k * (GLOW[1] * Math.exp(-((dd / GLOW[0]) ** 2)) + GLOW[3] * Math.exp(-dd / GLOW[2]));
      r += l.colour[0] * k;
      g += l.colour[1] * k;
      b += l.colour[2] * k;
    }
    // falling leaves: dark, glinting when they turn their face to a beam
    for (const f of FALL) {
      const dx = X - f.x, dy = Y - f.y;
      if (dx * dx + dy * dy > f.size * f.size) continue;
      const ca = Math.cos(f.ang), sa = Math.sin(f.ang);
      const u = (dx * ca + dy * sa) / f.size, v = (-dx * sa + dy * ca) / f.size;
      const w = 0.1 + 0.32 * Math.abs(Math.cos(f.flip));
      const c = ss(1 + (pw / f.size) * 2, 1 - (pw / f.size) * 2, Math.hypot(u / 0.5, v / w));
      if (c <= 0) continue;
      const gl = (0.15 + 1.6 * Math.pow(Math.max(0, Math.sin(f.flip)), 4)) * (0.2 + 3 * bm) * sunVis;
      r += (P.leaf[0] + P.lit[0] * gl - r) * c;
      g += (P.leaf[1] + P.lit[1] * gl - g) * c;
      b += (P.leaf[2] + P.lit[2] * gl - b) * c;
    }
    // the bird, between the middle and near leaves, its edges lit by the sun
    if (bird.on) {
      const c = birdAt(X, Y, pw);
      if (c > 0) {
        const rim = 4 * c * (1 - c) * Math.exp(-d / 0.08) * 1.4;
        r += (0.004 + bird.rim[0] * rim - r) * c;
        g += (0.006 + bird.rim[1] * rim - g) * c;
        b += (0.006 + bird.rim[2] * rim - b) * c;
      }
    }
  }
  // beams in the drifting mist, streaked
  const mist = mistAt(X, Y);
  // rays within each shaft: thin, drifting slowly outward
  const sv = vn((Math.atan2(Y - SY, X - SX) + 4) * 150, d * 2.5 - T * 0.05, 77);
  const streak = 0.3 + 0.7 * sv;
  const rv = sunVis * Math.pow(bm, 1.4) * (0.5 * ss(0.02, 0.14, d) * Math.exp(-d / 0.75) + 0.025 * Math.exp(-d / 0.05)) * streak * mist * (1 + 1.6 * flash + 1.2 * pulseA);
  const rr = (P.ray[0] + (pulseC[0] - P.ray[0]) * pulseA) * rv, rg = (P.ray[1] + (pulseC[1] - P.ray[1]) * pulseA) * rv, rb = (P.ray[2] + (pulseC[2] - P.ray[2]) * pulseA) * rv;
  r += rr + P.mist[0] * 0.03 * mist;
  g += rg + P.mist[1] * 0.03 * mist;
  b += rb + P.mist[2] * 0.03 * mist;
  let qr = 0, qg = 0, qb = 0; // the tinted beams
  if (STYLE === "beam" && GLOWS.length) {
    // waiting apps: a sunbeam each, in the app's colour
    const ang = Math.atan2(Y - SY, X - SX);
    const base = sunVis * Math.pow(bm, 1.4) * 2.2 * ss(0.04, 0.14, d) * Math.exp(-d / 0.9) * (0.3 + 0.7 * streak) * mist;
    for (const l of GLOWS) {
      let da = ang - l.th; // wrapped to -pi..pi without more trigonometry
      if (da > Math.PI) da -= TAU;
      else if (da < -Math.PI) da += TAU;
      da /= BEAM_W;
      if (Math.abs(da) > 3) continue;
      const k = l.k * Math.exp(-da * da) * base;
      qr += l.colour[0] * k;
      qg += l.colour[1] * k;
      qb += l.colour[2] * k;
    }
    r += qr;
    g += qg;
    b += qb;
  }
  rayShare = (0.2126 * (rr + qr) + 0.7152 * (rg + qg) + 0.0722 * (rb + qb)) / Math.max(1e-4, 0.2126 * r + 0.7152 * g + 0.0722 * b);
  // tone map: bright things roll off instead of clipping
  out[0] = Math.pow(1 - Math.exp(-Math.max(0, r) * EXPO), 0.85);
  out[1] = Math.pow(1 - Math.exp(-Math.max(0, g) * EXPO), 0.85);
  out[2] = Math.pow(1 - Math.exp(-Math.max(0, b) * EXPO), 0.85);
}

let dims = null;
const lit = [0, 0, 0];
const res = [[0, 0, 0], " ", ""];
const css = new Map();
const q31 = (v) => Math.round(clamp(v) * 31);
function cssOf(r, g, b) {
  const key = (r << 10) | (g << 5) | b;
  let s = css.get(key);
  if (!s) css.set(key, (s = `rgb(${Math.round((r * 255) / 31)},${Math.round((g * 255) / 31)},${Math.round((b * 255) / 31)})`));
  return s;
}
function sample(X, Y) {
  const cw = dims.cw / dims.H, ch = dims.ch / dims.H;
  const bm = beamAt(X, Y);
  light(X, Y, cw, bm, lit);
  // a character by brightness; colour exposed to match (a character covers only part of its cell)
  const l = 0.2126 * lit[0] + 0.7152 * lit[1] + 0.0722 * lit[2];
  const le = 1 - Math.exp(-l * CHAR_GAIN), E = le / Math.max(l, 0.001);
  let chr = " ", cr = 0, cg = 0, cb = 0;
  if (le >= 0.17) {
    chr = rayShare > 0.7 && le < 0.6 ? rayGlyph(X, Y) : INK[Math.min(INK.length - 1, Math.floor(Math.pow(le, 0.75) * INK.length))];
    cr = q31(lit[0] * E + 0.04);
    cg = q31(lit[1] * E + 0.04);
    cb = q31(lit[2] * E + 0.04);
  }
  // dust: smaller than a cell, so it gets a character of its own
  const mv = moteAt(X, Y, cw, ch, bm);
  if (mv > 0.05) {
    chr = mv > 0.35 ? "*" : mv > 0.15 ? "'" : ".";
    const k = Math.min(1, 0.45 + mv * 1.4);
    cr = q31(P.sun[0] * k);
    cg = q31(P.sun[1] * k);
    cb = q31(P.sun[2] * k);
  }
  res[0][0] = cr / 31;
  res[0][1] = cg / 31;
  res[0][2] = cb / 31;
  res[1] = chr;
  res[2] = chr === " " ? "#000" : cssOf(cr, cg, cb);
  return res;
}

// ---- the GPU renderer: the same maths in GLSL ----
const f = (v) => (Number.isInteger(v) ? v.toFixed(1) : String(v));
const v3 = (c) => `vec3(${c.map(f).join(", ")})`;
const COMMON = `
uniform sampler2D uMask;
uniform sampler2D uBeam;
uniform vec2 uMaskSize;
uniform float uA, uT, uGust, uSX, uSY, uRMax;
uniform vec4 uBird;     // x, y, size, span
uniform vec3 uBirdDir;  // fx, fy, on
const float TAU = 6.28318530718;
const float PI = 3.14159265359;
const float SUN_R = ${f(SUN_R)};
const float ROCC = ${f(ROCC)};
const int NA = ${NA};
const int NR = ${NR};
const float SWAY[3] = float[3](${LAYERS.map((l) => f(l.sway)).join(", ")});
const float RUSTLE[3] = float[3](${LAYERS.map((l) => f(l.rustle)).join(", ")});
float hash3(int x, int y, int z) {
  uint h = uint(x) * 374761393u + uint(y) * 668265263u + uint(z) * 2147483647u;
  h = (h ^ (h >> 13u)) * 1274126177u;
  h = h ^ (h >> 16u);
  return float(h) / 4294967296.0;
}
float ss(float a, float b, float x) { float t = clamp((x - a) / (b - a), 0.0, 1.0); return t * t * (3.0 - 2.0 * t); }
float vn(float x, float y, int s) {
  int i = int(floor(x)), j = int(floor(y));
  float fx = x - floor(x), fy = y - floor(y);
  float u = fx * fx * (3.0 - 2.0 * fx), v = fy * fy * (3.0 - 2.0 * fy);
  float a = hash3(i, j, s), b = hash3(i + 1, j, s), c = hash3(i, j + 1, s), d = hash3(i + 1, j + 1, s);
  return a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v;
}
float maskAt(int i, float X, float Y) {
  float fx = clamp(X / uA, 0.0, 1.0) * (uMaskSize.x - 1.0), fy = clamp(Y, 0.0, 1.0) * (uMaskSize.y - 1.0);
  int x0 = min(int(uMaskSize.x) - 2, int(floor(fx))), y0 = min(int(uMaskSize.y) - 2, int(floor(fy)));
  float tx = fx - float(x0), ty = fy - float(y0);
  float m00 = texelFetch(uMask, ivec2(x0, y0), 0)[i], m10 = texelFetch(uMask, ivec2(x0 + 1, y0), 0)[i];
  float m01 = texelFetch(uMask, ivec2(x0, y0 + 1), 0)[i], m11 = texelFetch(uMask, ivec2(x0 + 1, y0 + 1), 0)[i];
  float a = m00 + (m10 - m00) * tx, b = m01 + (m11 - m01) * tx;
  return a + (b - a) * ty;
}
float maskW(int i, float X, float Y) {
  float fi = float(i);
  float wave = sin(uT * 0.9 - X * 2.4 + fi) * 0.6 + sin(uT * 0.53 - X * 1.3 + Y * 0.9 + fi * 2.0) * 0.4;
  float ox = SWAY[i] * uGust * wave, oy = SWAY[i] * 0.4 * uGust * sin(uT * 0.7 - X * 1.7 + Y + fi);
  if (RUSTLE[i] > 0.0) {
    float rs = RUSTLE[i] * uGust;
    ox += rs * (vn(X * 38.0 + uT * 1.6, Y * 38.0, 300 + i) - 0.5);
    oy += rs * (vn(X * 38.0, Y * 38.0 + uT * 1.8, 400 + i) - 0.5);
  }
  return maskAt(i, X + ox, Y + oy);
}
float birdAt(float X, float Y, float pw) {
  float rx = X - uBird.x, ry = Y - uBird.y;
  float a = (rx * uBirdDir.x + ry * uBirdDir.y) / uBird.z, b = (-rx * uBirdDir.y + ry * uBirdDir.x) / uBird.z;
  if (a > 0.4 || a < -0.5 || abs(b) > 0.7) return 0.0;
  float e = pw / uBird.z;
  float c = ss(1.0 + e / 0.055, 1.0 - e / 0.055, length(vec2(a / 0.2, b / 0.055)));
  float hs = 0.62 * uBird.w, ab = abs(b);
  if (ab < hs) {
    float r = ab / hs;
    float lead = 0.07 - 0.16 * pow(r, 1.6);
    float chord = 0.24 * pow(max(0.0, 1.0 - pow(r, 1.8)), 0.6) + 0.012;
    c = max(c, ss(-e, e, min(min(lead - a, a - (lead - chord)), hs - ab)));
  }
  if (a < -0.12 && a > -0.34) c = max(c, ss(-e, e, min(0.03 + (-0.12 - a) * 0.3 - ab, a + 0.34)));
  return c;
}
float blocks(float X, float Y) {
  if (X < 0.0 || X > uA || Y < 0.0 || Y > 1.0) return 1.0;
  float t = (1.0 - 0.3 * maskW(0, X, Y)) * (1.0 - 0.9 * maskW(1, X, Y));
  if (uBirdDir.z > 0.5) t *= 1.0 - birdAt(X, Y, 0.004);
  return t;
}`;

// the beam table: one texel per direction (x) and distance (y)
const BEAM_FS = `#version 300 es
precision highp float;
precision highp int;
${COMMON}
out vec4 o;
void main() {
  int a = int(floor(gl_FragCoord.x)), k = int(floor(gl_FragCoord.y));
  float th = float(a) / float(NA) * TAU - PI;
  float c = cos(th), s = sin(th);
  float cum = 1.0, prev = 0.0;
  for (int j = 0; j < NR; j++) {
    if (j > k) break;
    float r = uRMax * pow(float(j) / float(NR - 1), 1.5);
    if (r > SUN_R && r < ROCC && cum > 0.002) cum *= pow(blocks(uSX + c * r, uSY + s * r), (r - prev) / 0.018);
    prev = r;
  }
  o = vec4(cum, 0.0, 0.0, 1.0);
}`;

const LIGHT_GLSL = `
precision highp int;
${COMMON}
uniform float uSunVis, uFlash, uPulseA, uMoteX, uMoteY;
uniform vec3 uPulseC, uRim;
uniform vec4 uGlow[8];    // x, y, strength (0: none), beam angle
uniform vec3 uGlowC[8];
uniform vec4 uFall[5];    // x, y, size, angle
uniform float uFlip[5];
const vec3 SUN = ${v3(P.sun)}, SKY = ${v3(P.sky)}, MIST = ${v3(P.mist)}, RAY = ${v3(P.ray)};
const vec3 LEAF = ${v3(P.leaf)}, LIT = ${v3(P.lit)}, HAZE = ${v3(P.haze)};
const bool BEAMS = ${STYLE === "beam"};
const float BEAM_W = ${f(BEAM_W)};
const float LLIT[3] = float[3](${LAYERS.map((l) => f(l.lit)).join(", ")});
const float LHAZE[3] = float[3](${LAYERS.map((l) => f(l.haze)).join(", ")});
float beamAt(float X, float Y) {
  float dx = X - uSX, dy = Y - uSY, d = length(vec2(dx, dy));
  float fa = (atan(dy, dx) + PI) / TAU * float(NA);
  float fr = min(float(NR) - 1.001, float(NR - 1) * pow(min(1.0, d / uRMax), 1.0 / 1.5));
  float af = floor(fa);
  int a0 = ((int(af) % NA) + NA) % NA, a1 = (a0 + 1) % NA;
  float ta = fa - af;
  int k0 = int(floor(fr));
  float tk = fr - float(k0);
  float b00 = texelFetch(uBeam, ivec2(a0, k0), 0).r, b01 = texelFetch(uBeam, ivec2(a0, k0 + 1), 0).r;
  float b10 = texelFetch(uBeam, ivec2(a1, k0), 0).r, b11 = texelFetch(uBeam, ivec2(a1, k0 + 1), 0).r;
  float b0 = b00 + (b01 - b00) * tk, b1 = b10 + (b11 - b10) * tk;
  return b0 + (b1 - b0) * ta;
}
float fbm3(float x, float y, int s) {
  float t = 0.0, a = 0.5, f = 1.0, n = 0.0;
  for (int k = 0; k < 3; k++) { t += a * vn(x * f, y * f, s + k * 17); n += a; a *= 0.5; f *= 2.03; }
  return t / n;
}
float moteAt(float X, float Y, float cw, float ch, float bm) {
  float G = ${f(MOTE_G)};
  float qx = (X - uMoteX) / G, qy = (Y - uMoteY) / G;
  int ix = int(floor(qx)), iy = int(floor(qy));
  float h1 = hash3(ix, iy, 61);
  if (h1 > 0.22) return 0.0;
  float ph = hash3(ix, iy, 64);
  float px = float(ix) + 0.15 + 0.7 * hash3(ix, iy, 62), py = float(iy) + 0.15 + 0.7 * hash3(ix, iy, 63) + 0.25 * sin(uT * 0.3 + h1 * 40.0);
  if (abs((qx - px) * G) > cw * 0.5 || abs((qy - py) * G) > ch * 0.5) return 0.0;
  float tw = 0.5 + 0.5 * sin(uT * (1.5 + 2.0 * ph) + ph * 30.0);
  return bm * uSunVis * tw * (0.4 + 0.6 * ph) * 2.2;
}
float gRayShare = 0.0;
vec3 light(float X, float Y, float pw, float bm) {
  float d = length(vec2(X - uSX, Y - uSY));
  float disk = ss(SUN_R * 1.15, SUN_R * 0.85, d);
  float glow = 0.55 * exp(-d / 0.03) + 0.1 * exp(-d / 0.12);
  float sk = (0.55 + 0.45 * (1.0 - Y)) * 0.6;
  vec3 tint = SUN + (uPulseC - SUN) * uPulseA * 0.7;
  vec3 col = SUN * disk * 3.0 + tint * glow + SKY * sk;
  float near = exp(-d / 0.16);
  float M[3];
  M[2] = maskW(2, X, Y);
  M[1] = M[2] > 0.995 ? 0.0 : maskW(1, X, Y);
  M[0] = M[2] > 0.995 || M[1] > 0.995 ? 0.0 : maskW(0, X, Y);
  for (int i = 0; i < 3; i++) {
    if (i < 2 && M[2] > 0.995) continue;
    if (i == 0 && M[1] > 0.995) continue;
    float m = M[i];
    if (m > 0.001) {
      float lit = LLIT[i] * (near * 0.75 + 4.0 * m * (1.0 - m) * near * 1.6);
      float hz = LHAZE[i] * (0.45 + 0.9 * exp(-d / 0.35));
      col += (LEAF + LIT * lit + HAZE * hz - col) * m;
    }
    if (i != 1) continue;
    for (int k = 0; k < 8; k++) {
      if (BEAMS || uGlow[k].z <= 0.0) continue;
      float dd = length(vec2(X - uGlow[k].x, Y - uGlow[k].y));
      if (dd > 0.09) continue;
      float q = dd / ${f(GLOW[0])};
      col += uGlowC[k] * (uGlow[k].z * (${f(GLOW[1])} * exp(-q * q) + ${f(GLOW[3])} * exp(-dd / ${f(GLOW[2])})));
    }
    for (int k = 0; k < 5; k++) {
      vec4 F = uFall[k];
      float dx = X - F.x, dy = Y - F.y;
      if (dx * dx + dy * dy > F.z * F.z) continue;
      float ca = cos(F.w), sa = sin(F.w);
      float u = (dx * ca + dy * sa) / F.z, v = (-dx * sa + dy * ca) / F.z;
      float w = 0.1 + 0.32 * abs(cos(uFlip[k]));
      float c = ss(1.0 + pw / F.z * 2.0, 1.0 - pw / F.z * 2.0, length(vec2(u / 0.5, v / w)));
      if (c <= 0.0) continue;
      float gl = (0.15 + 1.6 * pow(max(0.0, sin(uFlip[k])), 4.0)) * (0.2 + 3.0 * bm) * uSunVis;
      col += (LEAF + LIT * gl - col) * c;
    }
    if (uBirdDir.z > 0.5) {
      float c = birdAt(X, Y, pw);
      if (c > 0.0) {
        float rim = 4.0 * c * (1.0 - c) * exp(-d / 0.08) * 1.4;
        col += (vec3(0.004, 0.006, 0.006) + uRim * rim - col) * c;
      }
    }
  }
  float mist = 0.1 + 0.9 * fbm3(X * 2.2 + uT * 0.035, Y * 4.5 - uT * 0.012, 91);
  float sv = vn((atan(Y - uSY, X - uSX) + 4.0) * 150.0, d * 2.5 - uT * 0.05, 77);
  float streak = 0.3 + 0.7 * sv;
  float rv = uSunVis * pow(bm, 1.4) * (0.5 * ss(0.02, 0.14, d) * exp(-d / 0.75) + 0.025 * exp(-d / 0.05)) * streak * mist * (1.0 + 1.6 * uFlash + 1.2 * uPulseA);
  vec3 ray = (RAY + (uPulseC - RAY) * uPulseA) * rv;
  col += ray + MIST * 0.03 * mist;
  vec3 LUM = vec3(0.2126, 0.7152, 0.0722);
  vec3 btint = vec3(0.0); // the tinted beams
  if (BEAMS) {
    float ang = atan(Y - uSY, X - uSX);
    float base = uSunVis * pow(bm, 1.4) * 2.2 * ss(0.04, 0.14, d) * exp(-d / 0.9) * (0.3 + 0.7 * streak) * mist;
    for (int k = 0; k < 8; k++) {
      if (uGlow[k].z <= 0.0) continue;
      float da = ang - uGlow[k].w;
      if (da > PI) da -= TAU;
      else if (da < -PI) da += TAU;
      da /= BEAM_W;
      if (abs(da) > 3.0) continue;
      btint += uGlowC[k] * (uGlow[k].z * exp(-da * da) * base);
    }
    col += btint;
  }
  gRayShare = dot(ray + btint, LUM) / max(1e-4, dot(col, LUM));
  return pow(1.0 - exp(-max(col, 0.0) * ${f(EXPO)}), vec3(0.85));
}
float q31(float v) { return floor(clamp(v, 0.0, 1.0) * 31.0 + 0.5); }
vec4 sampleCell4(vec2 Pc) {
  vec2 cs = uCell / uH;
  float bm = beamAt(Pc.x, Pc.y);
  vec3 lit = light(Pc.x, Pc.y, cs.x, bm);
  float l = dot(lit, vec3(0.2126, 0.7152, 0.0722));
  float le = 1.0 - exp(-l * ${f(CHAR_GAIN)}), E = le / max(l, 0.001);
  float slot = 0.0;
  vec3 c = vec3(0.0);
  if (le >= 0.17) {
    slot = min(${INK.length - 1}.0, floor(pow(le, 0.75) * ${INK.length}.0));
    if (gRayShare > 0.7 && le < 0.6) {
      float dx = Pc.x - uSX, dy = Pc.y - uSY, ax = abs(dx), ay = abs(dy);
      slot = ay < 0.35 * ax ? ${SLOT_DASH}.0 : ay > 2.8 * ax ? ${SLOT_BAR}.0 : dx * dy > 0.0 ? ${SLOT_BS}.0 : ${SLOT_SL}.0;
    }
    c = vec3(q31(lit.r * E + 0.04), q31(lit.g * E + 0.04), q31(lit.b * E + 0.04));
  }
  float mv = moteAt(Pc.x, Pc.y, cs.x, cs.y, bm);
  if (mv > 0.05) {
    slot = mv > 0.35 ? ${SLOT_STAR}.0 : mv > 0.15 ? ${SLOT_TICK}.0 : ${SLOT_DOT}.0;
    float k = min(1.0, 0.45 + mv * 1.4);
    c = vec3(q31(SUN.r * k), q31(SUN.g * k), q31(SUN.b * k));
  }
  // the glyph pass rounds colours to 0..255 itself
  return vec4(c / 31.0, slot);
}`;

let beamProg = null, beamTex = null, beamFbo = null, maskTex = null, vao = null;
function setCommon(gl, u) {
  gl.uniform2f(u.uMaskSize, MW, MH);
  gl.uniform1f(u.uA, A);
  gl.uniform1f(u.uT, T);
  gl.uniform1f(u.uGust, gust);
  gl.uniform1f(u.uSX, SX);
  gl.uniform1f(u.uSY, SY);
  gl.uniform1f(u.uRMax, RMAX);
  gl.uniform4f(u.uBird, bird.x, bird.y, bird.size, bird.span);
  gl.uniform3f(u.uBirdDir, bird.fx, bird.fy, bird.on ? 1 : 0);
}
const glowBuf = new Float32Array(32), glowCBuf = new Float32Array(24), fallBuf = new Float32Array(20), flipBuf = new Float32Array(5);
const gpu = {
  glsl: LIGHT_GLSL,
  ramp: RAMP,
  init(gl) {
    if (!gl.getExtension("EXT_color_buffer_float")) return false; // the beam table needs full floats
    beamProg = compile(gl, QUAD_VS, BEAM_FS);
    beamTex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, beamTex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.R32F, NA, NR, 0, gl.RED, gl.FLOAT, null);
    for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.NEAREST], [gl.TEXTURE_MAG_FILTER, gl.NEAREST], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
    beamFbo = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, beamFbo);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, beamTex, 0);
    const ok = gl.checkFramebufferStatus(gl.FRAMEBUFFER) === gl.FRAMEBUFFER_COMPLETE;
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    maskTex = gl.createTexture();
    vao = gl.createVertexArray();
    return ok;
  },
  pre(gl) {
    if (!MW) return;
    if (maskDirty) {
      // the three layers as r, g, b of one texture
      const rgba = new Uint8Array(MW * MH * 4);
      for (let i = 0; i < MW * MH; i++) {
        rgba[i * 4] = MASK[0][i];
        rgba[i * 4 + 1] = MASK[1][i];
        rgba[i * 4 + 2] = MASK[2][i];
        rgba[i * 4 + 3] = 255;
      }
      gl.bindTexture(gl.TEXTURE_2D, maskTex);
      gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, MW, MH, 0, gl.RGBA, gl.UNSIGNED_BYTE, rgba);
      for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.NEAREST], [gl.TEXTURE_MAG_FILTER, gl.NEAREST], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
      maskDirty = false;
    }
    // the beam table
    gl.bindVertexArray(vao);
    gl.bindFramebuffer(gl.FRAMEBUFFER, beamFbo);
    gl.viewport(0, 0, NA, NR);
    gl.useProgram(beamProg.p);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, maskTex);
    gl.uniform1i(beamProg.u.uMask, 1);
    setCommon(gl, beamProg.u);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  },
  bind(gl, u, unit) {
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, maskTex);
    gl.uniform1i(u.uMask, unit);
    gl.activeTexture(gl.TEXTURE0 + unit + 1);
    gl.bindTexture(gl.TEXTURE_2D, beamTex);
    gl.uniform1i(u.uBeam, unit + 1);
    setCommon(gl, u);
    gl.uniform1f(u.uSunVis, sunVis);
    gl.uniform1f(u.uFlash, flash);
    gl.uniform1f(u.uPulseA, pulseA);
    gl.uniform3f(u.uPulseC, pulseC[0], pulseC[1], pulseC[2]);
    gl.uniform3f(u.uRim, bird.rim[0], bird.rim[1], bird.rim[2]);
    gl.uniform1f(u.uMoteX, moteOX);
    gl.uniform1f(u.uMoteY, moteOY);
    glowBuf.fill(0);
    GLOWS.forEach((g, k) => {
      glowBuf.set([g.x, g.y, Math.max(1e-4, g.k), g.th], k * 4);
      glowCBuf.set(g.colour, k * 3);
    });
    gl.uniform4fv(u["uGlow[0]"], glowBuf);
    gl.uniform3fv(u["uGlowC[0]"], glowCBuf);
    FALL.forEach((l, k) => {
      fallBuf.set([l.x, l.y, l.size, l.ang], k * 4);
      flipBuf[k] = l.flip;
    });
    gl.uniform4fv(u["uFall[0]"], fallBuf);
    gl.uniform1fv(u["uFlip[0]"], flipBuf);
  },
};

// ---- start ----
setPalette();
startScene({
  label: "Looking up through a forest canopy at the sun: leaves sway in the wind, beams of light come through the gaps into the mist, and now and then a bird glides across the sun, drawn in glowing coloured characters.",
  fps: () => (document.documentElement.dataset.renderer === "gpu" ? 20 : 10), // the CPU's cells cost far more (~55 ms a frame at 1080p)
  fontPx: (H) => Math.max(6, Math.min(10, H / 120)),
  wash: WASH,
  layout(d) {
    dims = d;
    A = d.A;
    SX = 0.6 * A;
    SY = A >= 1 ? 0.36 : 0.3;
    RMAX = Math.hypot(Math.max(SX, A - SX), Math.max(SY, 1 - SY)) + 0.02;
    buildMasks();
    pickSpots();
    pickAngles();
  },
  frame(t) {
    step(t);
    if (document.documentElement.dataset.renderer !== "gpu") {
      buildBeams();
      buildMist();
    }
  },
  sample: (X, Y) => sample(X, Y),
  gpu,
});

// ?debug: window.__canopy() for checking the state in a browser
if (params.has("debug"))
  window.__canopy = () => {
    let s = 0, far = 0;
    for (let a = 0; a < NA; a++) (s += BEAM[a * NR + 40]), (far += BEAM[a * NR + NR - 1]);
    return { angles: ANGLES, A, SX, SY, RMAX, MW, MH, sunVis, gust, flash, pulseA, bird: { ...bird }, beam40: s / NA, beamEnd: far / NA, glows: GLOWS.length, spots: SPOTS, cov: MASK.map((m) => (m.reduce((a, v) => a + v, 0) / m.length / 255).toFixed(2)), ring: [0, 1, 2].map((i) => { let s = 0; for (let k = 0; k < 64; k++) s += maskAt(i, SX + Math.cos(k / 10.2) * 0.2 / 0.85, SY + Math.sin(k / 10.2) * 0.2); return (s / 64).toFixed(2); }) };
  };
// ?debug: __canopyBench(n) times the per-frame work (ms): the shared state,
// the CPU's beam table and cells, and the GPU's beam pass (waited for)
if (params.has("debug"))
  window.__canopyBench = (n = 10) => {
    const time = (fn) => {
      const s = performance.now();
      for (let i = 0; i < n; i++) fn(i);
      return +((performance.now() - s) / n).toFixed(2);
    };
    const out = { cells: dims.cols * dims.rows, step: time((i) => step(30 + i * 0.05)), beamsCPU: time(buildBeams), mistCPU: time(buildMist) };
    out.cellsCPU = time(() => {
      for (let r = 0; r < dims.rows; r++) for (let c = 0; c < dims.cols; c++) sample(((c + 0.5) * dims.cw) / dims.H, ((r + 0.5) * dims.ch) / dims.H);
    });
    const gl = beamProg && document.querySelector("canvas")?.getContext("webgl2");
    if (gl) {
      const px = new Uint8Array(4);
      out.beamsGPU = time(() => {
        gpu.pre(gl);
        gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
      });
    }
    return out;
  };
// ?demo: three waiting apps from the start (for stills and screenshots)
if (params.has("demo"))
  apps.waiting = [
    [0.15, 0.85, 0.35],
    [0.88, 0.25, 0.55],
    [0.4, 0.45, 1],
  ].map((colour, i) => ({ source: "demo" + i, colour, i, born: realNow() - 5 }));
