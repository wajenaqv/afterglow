// Marble: fine lines of light combed through liquid, after the owner's own
// hand-made marbled wallpapers (wine on black). The lines bunch where the flow
// squeezes them and open into dark pools; where they crowd closer than a
// character they melt into a soft glowing band. It drifts very slowly.
//
// The lines are the crests of one phase field: a slant across the screen bent
// by noise that is itself bent by noise (domain warping), so they never cross.
// A second warped noise lights some ribbons and leaves the pools between dark.
// Drawn by sheen.js: a soft wash of the light, and a character in nearly every
// lit cell, along the line there.
//
// Reactions run along the lines: a message is a drop of the app's colour that
// spreads along one line; every waiting app keeps a stretch of one line lit in
// its colour, breathing (rest the cursor on it 0.8 s to mark it seen); a flash
// brightens everything.
//
// Two looks. The default (owner, 2026-12-03: "marble in satin style, with the
// sheen") draws each marbled band like a fold of satin: a soft side, a narrow
// bright shoulder, fine streaks along it. ?look=lines is the first look: every
// crest a hairline with dark between.
//
// Options: ?tint=natural (wine)|emerald|cool|warm|grey|green ?look=lines ?debug

import { params, hash } from "./common.js";
import { startSheen, vnq as vn, f1, smooth } from "./sheen.js";
import { watchSeen } from "./techy.js";
import { MARBLE } from "./palettes.js";
import { trackApps, now as clock } from "./waiting.js";

const P = MARBLE[params.get("tint")] ?? MARBLE.natural;
const TAU = Math.PI * 2;
const MS = 0.95; // the warp's scale (screen heights)
const LINES = params.get("look") === "lines";
const SPACING = LINES ? 1.9 : 5.5; // how far apart the bands are (x 2.6 rows), where the flow neither squeezes nor spreads them
const MAX = 8; // reactions drawn at once
// a reaction's reach across the bands (radians of phase), its base light and its own glow:
// in the sheen look it takes a whole band and stands well clear of the wine
const RW = LINES ? 1.1 : 2.6, RB = LINES ? 0.25 : 0.5, RG = LINES ? 0.12 : 0.3;
// where waiting apps' lines are lit: shares of the width and height (clear of the icons on the left)
const SPOTS = [[0.55, 0.3], [0.78, 0.64], [0.38, 0.7], [0.86, 0.22], [0.66, 0.85], [0.3, 0.38], [0.92, 0.48], [0.48, 0.52]];

let LN = 17; // lines per screen height along the slant, from the row height (layout)
let A = 16 / 9, H = 900, T = 20;

const fbm2 = (x, y) => 0.84 * vn(x, y, 1) + 0.16 * vn(1.97 * x + 17.1, 1.97 * y + 3.7, 2);
const fbm3 = (x, y) => 0.57 * vn(x, y, 3) + 0.29 * vn(2.03 * x + 17.1, 2.03 * y + 3.7, 4) + 0.14 * vn(4.1 * x - 7.3, 4.1 * y + 11.9, 5);
const Q = [0, 0];
// the lines' phase at (x, y), in screen heights; Q: the first warp there
function phase(x, y, t) {
  const qx = fbm2(MS * x, MS * y + t * 0.012), qy = fbm2(MS * x + 5.2 - t * 0.01, MS * y + 1.3);
  const r = fbm2(MS * x + 2.4 * qx + 1.7, MS * y + 2.4 * qy + 9.2 + t * 0.006);
  Q[0] = qx;
  Q[1] = qy;
  return TAU * LN * (0.62 * x + 0.3 * y + 1.6 * r);
}

// ---- reactions, set each frame for both renderers ----
const apps = trackApps({ onSeen: (a) => leaving.push({ i: a.i, colour: a.base, t0: clock() }) });
let leaving = [];
const F = { n: 0, flash: 0, at: new Float32Array(MAX * 4), c: new Float32Array(MAX * 4) };
const spotXY = (i) => (i < SPOTS.length ? [SPOTS[i][0] * A, SPOTS[i][1]] : [(0.3 + 0.62 * hash(i, 1, 77)) * A, 0.15 + 0.7 * hash(i, 2, 77)]);
function add(i, colour, strength, sig) {
  if (F.n === MAX || strength < 0.01) return;
  const [x, y] = spotXY(i);
  const p0 = Math.round(phase(x, y, T) / TAU) * TAU; // the crest of the line through the spot
  F.at.set([x, y, p0, sig], F.n * 4);
  F.c.set([colour[0], colour[1], colour[2], strength], F.n * 4);
  F.n++;
}
function frame(t, dims) {
  T = t;
  A = dims.A;
  H = dims.H;
  apps.tidy();
  F.n = 0;
  F.flash = apps.flash();
  for (const a of apps.waiting) add(a.i, a.colour, apps.lit(a), 0.18);
  leaving = leaving.filter((l) => clock() - l.t0 < 1.2);
  for (const l of leaving) add(l.i, l.colour, 1 - (clock() - l.t0) / 1.2, 0.18);
  for (const m of apps.messages) add(m.i, m.colour, apps.glow(m), 0.06 + 0.55 * smooth(0, 6, clock() - m.t0));
  watchSeen(apps.waiting, (a) => spotXY(a.i), H, 0.07);
}

// The CPU: the phase and warp of every cell worked out once a frame (one cell
// more each way), so a cell's forward differences are its neighbours' values
let G = null;
function cpuFrame({ cols, rows, cw, ch, H: h }) {
  const w = cols + 1, n = w * (rows + 1);
  if (!G || G.n !== n) G = { n, w, ph: new Float32Array(n), qx: new Float32Array(n), qy: new Float32Array(n) };
  for (let r = 0, i = 0; r <= rows; r++)
    for (let c = 0; c <= cols; c++, i++) {
      G.ph[i] = phase(((c + 0.5) * cw) / h, ((r + 0.5) * ch) / h, T);
      G.qx[i] = Q[0];
      G.qy[i] = Q[1];
    }
}

// ---- one cell's light (JS); LIGHT_GLSL is the same ----
function light(x, y, pix, o, dir, c, r) {
  const i = r * G.w + c, ph = G.ph[i], qx = G.qx[i], qy = G.qy[i];
  const gx = G.ph[i + 1] - ph, gy = G.ph[i + G.w] - ph; // per cell
  dir[0] = -gy / pix[1];
  dir[1] = gx / pix[0];
  const spacing = TAU / Math.max(Math.hypot(gx, gy), 1e-6); // cells between lines here
  const e = fbm3(1.15 * x + 2.2 * qx + 4.1, 1.15 * y + 2.2 * qy - 3.3 - T * 0.004);
  const res = smooth(1.3, 2.4, spacing); // 0 where the lines are too close to draw one by one
  const env = 0.1 + 0.9 * smooth(0.27, 0.52, e); // the pools: small, soft-edged, the bands only fading there
  let L, k, hollow, rw; // light, how far towards the highlight colour, shade in the pools, how strongly a reaction shows here
  if (LINES) {
    const crest = smooth(0.3, 1.0, 0.5 + 0.5 * Math.cos(ph)) ** 1.5; // a soft shoulder each side, so a line crossing cells fades from one to the next
    const line = res * crest + (1 - res) * 0.42;
    const sheen = 0.8 + 0.2 * Math.sin(ph * 0.045 + T * 0.15);
    L = env * (0.15 + 1.15 * line) * sheen * (1 + 0.8 * F.flash);
    k = smooth(0.25, 1.15, L);
    hollow = (1 - env) * 0.1;
    rw = res * (0.3 + 0.7 * crest) + (1 - res) * 0.6;
  } else {
    const diffuse = 0.5 + 0.5 * Math.sin(ph);
    const spec = Math.max(0, Math.cos(ph - 0.75)) ** 6; // the narrow bright shoulder
    const thread = 0.5 + 0.5 * Math.cos(ph * 5 + 9 * qy);
    const fine = thread ** 4 * (0.3 + 0.7 * diffuse); // streaks along every band
    const band = res * (0.5 * diffuse + 0.7 * spec) + (1 - res) * 0.45;
    L = env * (band * (0.8 + 0.35 * fine) + 0.25 * res * thread ** 12 * spec) * (1 + 0.8 * F.flash);
    k = smooth(0.35, 1.1, L);
    hollow = 0; // no shade colour in the pools: dim teal characters on wine read as a grey smudge (owner: "a weird dark spot")
    rw = 0.5 + spec;
  }
  for (let c = 0; c < 3; c++) o[c] = (P.line[c] + (P.hi[c] - P.line[c]) * k) * L + P.shade[c] * hollow;
  for (let i = 0; i < F.n; i++) {
    const j = i * 4, d = ph - F.at[j + 2];
    if (Math.abs(d) > 2 * RW) continue;
    const dx = x - F.at[j], dy = y - F.at[j + 1], sig = F.at[j + 3];
    const m = F.c[j + 3] * Math.exp(-((d / RW) ** 2)) * Math.exp(-(dx * dx + dy * dy) / (sig * sig)) * rw;
    const mm = Math.min(1, m);
    for (let c = 0; c < 3; c++) o[c] += (F.c[j + c] * (RB + 1.2 * L) - o[c]) * mm + F.c[j + c] * RG * m;
  }
}

const LIGHT_GLSL = `
uniform float uLN, uFlash;
uniform int uN;
uniform vec4 uAt[${MAX}], uC[${MAX}];
uniform vec3 uLine, uHi, uShade;
const float TAU = 6.2831853;
float fbm2(float x, float y) { return 0.84 * vnq(x, y, 1) + 0.16 * vnq(1.97 * x + 17.1, 1.97 * y + 3.7, 2); }
float fbm3(float x, float y) { return 0.57 * vnq(x, y, 3) + 0.29 * vnq(2.03 * x + 17.1, 2.03 * y + 3.7, 4) + 0.14 * vnq(4.1 * x - 7.3, 4.1 * y + 11.9, 5); }
vec2 gQ;
float phase(float x, float y) {
  float qx = fbm2(${f1(MS)} * x, ${f1(MS)} * y + uT * 0.012), qy = fbm2(${f1(MS)} * x + 5.2 - uT * 0.01, ${f1(MS)} * y + 1.3);
  float r = fbm2(${f1(MS)} * x + 2.4 * qx + 1.7, ${f1(MS)} * y + 2.4 * qy + 9.2 + uT * 0.006);
  gQ = vec2(qx, qy);
  return TAU * uLN * (0.62 * x + 0.3 * y + 1.6 * r);
}
vec3 cellLight(vec2 P, vec2 pix, out vec2 dir) {
  float ph = phase(P.x, P.y);
  vec2 q = gQ;
  float gx = phase(P.x + pix.x, P.y) - ph, gy = phase(P.x, P.y + pix.y) - ph;
  dir = vec2(-gy / pix.y, gx / pix.x);
  float spacing = TAU / max(length(vec2(gx, gy)), 1e-6);
  float e = fbm3(1.15 * P.x + 2.2 * q.x + 4.1, 1.15 * P.y + 2.2 * q.y - 3.3 - uT * 0.004);
  float res = smoothstep(1.3, 2.4, spacing);
  float env = 0.1 + 0.9 * smoothstep(0.27, 0.52, e);
  ${LINES ? `
  float crest = pow(smoothstep(0.3, 1.0, 0.5 + 0.5 * cos(ph)), 1.5);
  float line = res * crest + (1.0 - res) * 0.42;
  float sheen = 0.8 + 0.2 * sin(ph * 0.045 + uT * 0.15);
  float L = env * (0.15 + 1.15 * line) * sheen * (1.0 + 0.8 * uFlash);
  float k = smoothstep(0.25, 1.15, L), hollow = (1.0 - env) * 0.1;
  float rw = res * (0.3 + 0.7 * crest) + (1.0 - res) * 0.6;` : `
  float diffuse = 0.5 + 0.5 * sin(ph);
  float spec = pow(max(0.0, cos(ph - 0.75)), 6.0);
  float thread = 0.5 + 0.5 * cos(ph * 5.0 + 9.0 * q.y);
  float fine = pow(thread, 4.0) * (0.3 + 0.7 * diffuse);
  float band = res * (0.5 * diffuse + 0.7 * spec) + (1.0 - res) * 0.45;
  float L = env * (band * (0.8 + 0.35 * fine) + 0.25 * res * pow(thread, 12.0) * spec) * (1.0 + 0.8 * uFlash);
  float k = smoothstep(0.35, 1.1, L), hollow = 0.0;
  float rw = 0.5 + spec;`}
  vec3 o = mix(uLine, uHi, k) * L + uShade * hollow;
  for (int i = 0; i < ${MAX}; i++) {
    if (i >= uN) break;
    float d = ph - uAt[i].z;
    if (abs(d) > ${f1(2 * RW)}) continue;
    vec2 dd = P - uAt[i].xy;
    float m = uC[i].a * exp(-(d / ${f1(RW)}) * (d / ${f1(RW)})) * exp(-dot(dd, dd) / (uAt[i].w * uAt[i].w)) * rw;
    o += (uC[i].rgb * (${f1(RB)} + 1.2 * L) - o) * min(1.0, m) + uC[i].rgb * ${f1(RG)} * m;
  }
  return o;
}`;

startSheen({
  label: "Marbled lines of light combed through dark liquid, bunching and spreading, drawn in glowing characters over a soft wash of light.",
  debug: "marble",
  glsl: LIGHT_GLSL,
  light,
  cpuFrame,
  frame,
  layout(dims) {
    LN = 1 / (2.6 * SPACING * (dims.ch / dims.H));
  },
  bind(gl, u) {
    gl.uniform1f(u.uLN, LN);
    gl.uniform1f(u.uFlash, F.flash);
    gl.uniform1i(u.uN, F.n);
    gl.uniform4fv(u["uAt[0]"], F.at);
    gl.uniform4fv(u["uC[0]"], F.c);
    gl.uniform3fv(u.uLine, P.line);
    gl.uniform3fv(u.uHi, P.hi);
    gl.uniform3fv(u.uShade, P.shade);
  },
  look: LINES
    ? { wash: 0.26, wexp: 2.0, wpow: 1.6, lift: 0.35, t0: 0.01, gain: 3.0, base: 2.4, dice: 0.12, eq: false, white: 0.25 }
    : { wash: 0.28, wexp: 2.0, wpow: 1.5, lift: 0.7, t0: 0.01, gain: 5.0, base: 2.2, eq: "always", jitter: 8, white: 0.1 }, // satin's, but level strokes always "=" and a short turn
  state: () => ({ waiting: apps.waiting.map((a) => ({ source: a.source, at: spotXY(a.i).map((v) => +(v * H).toFixed(0)) })), reactions: F.n }),
});
