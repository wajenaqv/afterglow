// Attractor: the veils of a strange attractor (a Clifford map: the same two
// lines of trigonometry over and over). Hundreds of thousands of points of
// light fall on thin folded sheets; the numbers drift very slowly, so the
// folds breathe and slide without ever jumping to another shape.
//
// Reactions: a short line put through the map a few times comes out as a long
// thread lying exactly in the folds. A message is such a thread in the app's
// colour, sliding along as it fades; every waiting app keeps one, breathing,
// with a bright bead on it: rest the cursor on the bead to mark it seen. A
// flash lights every fold.
//
// Two renderers with the same maths: attractor-gl.js (points on the GPU) and
// light() here (fewer points on the CPU). Options: ?tint=natural|cool|warm|grey|green
// ?light=a|b|c (LOOKS below)

import { params, hash, HOVER, STILL, STILL_AT } from "./common.js";
import { startScene, reduced, smooth } from "./nightscene.js";
import { watchSeen } from "./techy.js";
import { ATTRACTOR } from "./palettes.js";
import { onCPU } from "./strands.js";
import { blur, inkCell, pointFont, pointFps, GLYPHS, INK } from "./points-cpu.js";
import { trackApps, now } from "./waiting.js";
import { attractorGL } from "./attractor-gl.js";

// ---- how the added-up light turns into characters: ?light= ----
// a: the first look (points-cpu.js inkCell): a 3x3 blur and light that is full
//    by the veils' median, so half of every veil is the densest character in
//    full colour: solid slabs with soft edges, the fuzz.
// Both others keep the range: the tone curve is (1 - e^(-E light))^G, so a
// veil's body sits mid-ramp and only folds and overlaps reach the dense
// characters; light under `speck` is not a dim character but a '.' in some
// cells, fewer the fainter it is (dither specks, then dark).
// b: crisp: a lighter blur (w: the side weight of each 1D pass, 0.25 = 1 2 1).
// c: folds: b plus an unsharp mask (k) against a 5x5 surround, so the folds'
//    bright edges stand out and the sheets between them thin into specks.
const LOOKS = {
  a: null,
  b: { w: 0.125, k: 0, E: 0.6, G: 1.2, speck: 0.07 },
  c: { w: 0.125, k: 1.4, E: 0.8, G: 1.25, speck: 0.07 },
};
const LOOK = params.get("light") in LOOKS ? LOOKS[params.get("light")] : LOOKS.b;

const PAL = ATTRACTOR[params.get("tint")] ?? ATTRACTOR.natural;
const apps = trackApps({ onSeen: (a) => apps.messages.push({ colour: a.colour, t0: now() - 0.5, tau: 2, i: a.i }) });

let dims = null, A = 1.78, cols = 0, rows = 0, ACC = null, TMP = null, RAW = null, WIDE = null;
function layout(d) {
  dims = d;
  ({ A, cols, rows } = d);
  ACC = null; // the CPU's buffers, made when it's the one drawing
}

// ---- this moment's shape ----
// Round one good, sparse set of numbers: further out it fills up into a disc
const F = { a: 0, b: 0, c: 0, d: 0, cs: 1, sn: 0, cx: 1, cy: 0.5, sx: 0.3, sy: 0.24, flash: 0, t: 0, threads: [] };
function setShape(t) {
  F.t = t;
  F.a = -1.62 + 0.035 * Math.sin(t * 0.05);
  F.b = 1.7 + 0.03 * Math.sin(t * 0.037 + 1);
  F.c = 0.68 + 0.05 * Math.sin(t * 0.043 + 2);
  F.d = -0.85 + 0.04 * Math.cos(t * 0.031);
  const rot = 1.25 + 0.1 * Math.sin(t * 0.02);
  F.cs = Math.cos(rot);
  F.sn = Math.sin(rot);
  F.cx = A * (A < 1 ? 0.52 : 0.59);
  F.cy = 0.5;
  // as large as fits (it spans about 3.3 x 3.8 in its own units)
  const s = Math.min(0.245, (A < 1 ? 0.27 : 0.235) * A);
  F.sx = s * (A < 1 ? 1 : 1.25);
  F.sy = s;
  F.flash = apps.flash();
  // threads: a short line from (x, y) towards (dx, dy), put through the map n times
  F.threads.length = 0;
  for (const w of apps.waiting) {
    const k = apps.lit(w), h = w.i * 2.399;
    const th = { x: 0.35 * Math.cos(h), y: 0.35 * Math.sin(h), dx: Math.cos(h + 1) * 0.09, dy: Math.sin(h + 1) * 0.09, n: 4, k, colour: w.colour };
    F.threads.push(th, { ...th, dx: 0.0035, dy: 0.0025, n: 4, k: k * 1.2, bead: true });
  }
  for (const m of apps.messages) {
    const k = apps.glow(m), h = m.i * 2.399 + 0.3, slide = 0.05 * (now() - m.t0);
    F.threads.push({ x: 0.35 * Math.cos(h) + slide * Math.cos(h + 1), y: 0.35 * Math.sin(h) + slide * Math.sin(h + 1), dx: Math.cos(h + 1) * 0.16, dy: Math.sin(h + 1) * 0.16, n: 4, k: 1.3 * k, colour: m.colour });
  }
}
function map(p) {
  const x = Math.sin(F.a * p[1]) + F.c * Math.cos(F.a * p[0]);
  p[1] = Math.sin(F.b * p[0]) + F.d * Math.cos(F.b * p[1]);
  p[0] = x;
}
const toScreen = (x, y) => [F.cx + (x * F.cs - y * F.sn) * F.sx, F.cy + (x * F.sn + y * F.cs) * F.sy];
// where a waiting app's bead is
function beadOf(w) {
  const h = w.i * 2.399, p = [0.35 * Math.cos(h), 0.35 * Math.sin(h)];
  for (let i = 0; i < 4; i++) map(p);
  return toScreen(...p);
}

// ---- the CPU renderer ----
// the crisper looks blur less, so they need more points against the grain
const CPU_POINTS = (params.has("fine") ? 70000 : 48000) * (LOOK ? 1.6 : 1);
const VEIL = 0.23, THREAD = 0.11;
const rand = (n, k) => {
  let h = Math.imul(n, 374761393) + Math.imul(k, 668265263);
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
};
function light() {
  if (!ACC) {
    ACC = new Float32Array(cols * rows * 3);
    TMP = new Float32Array(cols * rows * 3);
    if (LOOK) {
      RAW = new Float32Array(cols * rows * 3);
      WIDE = new Float32Array(cols * rows * 3);
    }
  }
  ACC.fill(0);
  const cw = dims.cw / dims.H, ch = dims.ch / dims.H, p = [0, 0];
  const put = (x, y, r, g, b) => {
    const s = toScreen(x, y), c = Math.floor(s[0] / cw), q = Math.floor(s[1] / ch);
    if (c < 0 || q < 0 || c >= cols || q >= rows) return;
    const i = (q * cols + c) * 3;
    ACC[i] += r;
    ACC[i + 1] += g;
    ACC[i + 2] += b;
  };
  const w = ((VEIL * (1 + 1.2 * F.flash) * cols * rows) / CPU_POINTS) * (0.06 / (F.sx * F.sy)) * 0.9;
  const per = 48; // points from one start, so few are spent finding the shape
  for (let n = 0; n < CPU_POINTS / per; n++) {
    p[0] = rand(n, 1) * 2 - 1;
    p[1] = rand(n, 2) * 2 - 1;
    for (let k = 0; k < 14; k++) map(p);
    for (let k = 0; k < per; k++) {
      const x0 = p[0], y0 = p[1];
      map(p);
      const h = 0.5 + 0.5 * Math.sin(1.1 * (p[0] - x0) + 0.7 * (p[1] - y0) + 0.03 * F.t);
      put(p[0], p[1], (PAL.a[0] + (PAL.b[0] - PAL.a[0]) * h) * w, (PAL.a[1] + (PAL.b[1] - PAL.a[1]) * h) * w, (PAL.a[2] + (PAL.b[2] - PAL.a[2]) * h) * w);
    }
  }
  for (const t of F.threads) {
    const N = t.bead ? 500 : 5000, g = ((THREAD * t.k * 5000) / N) * (t.bead ? 0.35 : 1) * (0.0076 / ch);
    for (let i = 0; i < N; i++) {
      const u = (i + 0.5) / N - 0.5;
      p[0] = t.x + t.dx * u;
      p[1] = t.y + t.dy * u;
      for (let k = 0; k < t.n; k++) map(p);
      put(p[0], p[1], t.colour[0] * g, t.colour[1] * g, t.colour[2] * g);
    }
  }
  if (!LOOK) {
    blur(ACC, TMP, cols);
    blur(ACC, TMP, cols); // twice: there are fewer points than on the GPU
    return;
  }
  sharpen(LOOK);
}
// one 1D pass of w, 1 - 2w, w along `step` (3: across; a row's length: down); past the edge is dark
function passW(from, to, step, w) {
  const n = from.length, row = cols * 3, m = 1 - 2 * w;
  if (step === 3)
    for (let r = 0; r < n; r += row)
      for (let i = r; i < r + row; i++) to[i] = w * ((i < r + 3 ? 0 : from[i - 3]) + (i >= r + row - 3 ? 0 : from[i + 3])) + m * from[i];
  else for (let i = 0; i < n; i++) to[i] = w * ((i < step ? 0 : from[i - step]) + (i + step >= n ? 0 : from[i + step])) + m * from[i];
}
// ACC = (1 + k) x (ACC blurred by w) - k x (ACC blurred 1 4 6 4 1), as attractor-gl.js
function sharpen({ w, k }) {
  const row = cols * 3;
  RAW.set(ACC);
  passW(RAW, TMP, 3, w);
  passW(TMP, ACC, row, w);
  if (!k) return;
  passW(RAW, TMP, 3, 0.25);
  passW(TMP, WIDE, 3, 0.25);
  passW(WIDE, TMP, row, 0.25);
  passW(TMP, WIDE, row, 0.25);
  for (let i = 0; i < ACC.length; i++) ACC[i] = Math.max(0, (1 + k) * ACC[i] - k * WIDE[i]);
}
// One cell's light -> [col, char, css] for looks b and c (a: inkCell); the
// same maths as attractor-gl.js
const COL = [0, 0, 0], BLANK = [COL, " ", "-"], CSS = new Map(), SPECK_LIFT = 0.8;
function inkLook(acc, i, cell, { E, G, speck }) {
  const top = Math.max(acc[i], acc[i + 1], acc[i + 2]);
  if (top <= 0) return BLANK;
  const full = 1 - Math.exp(-top * E), tone = 0.44 * full ** G;
  let n = 0, lift = SPECK_LIFT;
  if (tone < speck) {
    if (hash(cell[0], cell[1], 5) >= (tone / speck) ** 1.5) return BLANK;
  } else {
    while (n < 10 && INK[n] < tone * 1.2) n++;
    lift = Math.min(1, tone / INK[n]);
  }
  const hot = 0.3 * smooth(0.75, 1, full), d = (hash(cell[0], cell[1], 7) - 0.5) / 63;
  const Q = (v) => {
    const c = v / top;
    return Math.round(Math.min(1, Math.max(0, (c + (1 - c) * hot) * lift + d)) * 63) * 4;
  };
  const key = (Q(acc[i]) << 16) | (Q(acc[i + 1]) << 8) | Q(acc[i + 2]);
  let style = CSS.get(key);
  if (!style) CSS.set(key, (style = `rgb(${key >> 16},${(key >> 8) & 255},${key & 255})`));
  return [COL, GLYPHS[n], style];
}
let faint = 0;
const sample = LOOK
  ? (X, Y, t, cell) => inkLook(ACC, (cell[1] * cols + cell[0]) * 3, cell, LOOK)
  : (X, Y, t, cell) => inkCell(ACC, (cell[1] * cols + cell[0]) * 3, cell, faint);

function frame(t) {
  if (!dims) return;
  apps.tidy();
  setShape(STILL ? STILL_AT : reduced ? 40 : t);
  faint = onCPU() ? 0.03 : 0;
  if (document.documentElement.dataset.renderer !== "gpu") light();
  if (HOVER) watchSeen(apps.waiting, beadOf, dims.H, 0.06);
}

if (params.has("debug")) {
  // waiting apps' beads, in CSS px
  window.__attractorBeads = () => apps.waiting.map((w) => ({ source: w.source, at: beadOf(w).map((v) => Math.round(v * dims.H)) }));
  // the spread of the cells' light (CPU maths), for tuning LOOKS
  window.__attractor = () => {
    light();
    const v = [];
    for (let i = 0; i < ACC.length; i += 3) v.push(Math.max(ACC[i], ACC[i + 1], ACC[i + 2]));
    const lit = v.filter((x) => x > 0.005).sort((a, b) => a - b);
    const pc = (p) => +lit[Math.floor(p * (lit.length - 1))].toFixed(3);
    return { cols, rows, cells: v.length, lit: lit.length, p10: pc(0.1), p25: pc(0.25), p50: pc(0.5), p75: pc(0.75), p90: pc(0.9), p98: pc(0.98), max: pc(1) };
  };
}

startScene({
  label: "Thin folded veils of light, the shape of a strange attractor, slowly breathing.",
  fps: pointFps,
  layout,
  frame,
  fontPx: pointFont,
  sample,
  gpu: attractorGL(() => ({ F, PAL, cw: dims.cw / dims.H, ch: dims.ch / dims.H, VEIL, THREAD }), LOOK),
});
