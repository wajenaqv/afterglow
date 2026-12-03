// Satin: big soft folds of cloth, after the owner's own hand-made wallpapers:
// emerald where the light catches a fold (wine, the originals' colour, is a choice),
// near-black in the hollows, fine streaks running along every fold. The folds sway slowly.
//
// The folds are bands across one direction, bent by noise; a fold's light is
// a soft side (diffuse) and a narrow bright shoulder (the satin's sheen). A
// low noise decides where the cloth is lit at all, so some stretches stay
// dark green. Drawn by sheen.js: a soft wash of the light, and a character in
// nearly every lit cell, along the fold.
//
// Reactions: a message is a sheen of the app's colour sliding across the
// folds; every waiting app keeps a patch of a fold lit in its colour,
// breathing (rest the cursor on it 0.8 s to mark it seen); a flash brightens
// the cloth.
//
// Options: ?tint=natural (emerald)|wine|cool|warm|grey|green ?debug

import { params, hash } from "./common.js";
import { startSheen, vn, smooth } from "./sheen.js";
import { watchSeen } from "./techy.js";
import { SATIN } from "./palettes.js";
import { trackApps, now as clock } from "./waiting.js";

const P = SATIN[params.get("tint")] ?? SATIN.natural;
const TAU = Math.PI * 2;
const MAX = 8;
const SPOTS = [[0.55, 0.3], [0.78, 0.64], [0.38, 0.7], [0.86, 0.22], [0.66, 0.85], [0.3, 0.38], [0.92, 0.48], [0.48, 0.52]];
const SWEEP = 0.35; // how fast a message's sheen crosses the cloth (screen heights a second)

let A = 16 / 9, H = 900, T = 20;
let DX = 0.55, DY = 0.83; // across the folds (a portrait screen: more sideways)

const fbm3 = (x, y) => 0.57 * vn(x, y, 3) + 0.29 * vn(2.03 * x + 17.1, 2.03 * y + 3.7, 4) + 0.14 * vn(4.1 * x - 7.3, 4.1 * y + 11.9, 5);
const Wp = [0, 0];
// the folds' phase at (x, y); Wp: the warp there
function fold(x, y, t) {
  const wx = fbm3(0.9 * x + t * 0.01, 0.9 * y), wy = fbm3(0.9 * x + 7.7, 0.9 * y - t * 0.008);
  Wp[0] = wx;
  Wp[1] = wy;
  return TAU * (3.0 * (x * DX + y * DY + 0.9 * wx) + 0.7 * wy) + Math.sin(t * 0.12 + y * 2.0) * 0.6;
}

// ---- reactions, set each frame for both renderers ----
const apps = trackApps({ onSeen: (a) => leaving.push({ i: a.i, colour: a.base, t0: clock() }) });
let leaving = [];
// at: x, y, kind (0 a patch, 1 a sweep), where the sweep is; c: rgb, strength
const F = { n: 0, flash: 0, at: new Float32Array(MAX * 4), c: new Float32Array(MAX * 4) };
const spotXY = (i) => (i < SPOTS.length ? [SPOTS[i][0] * A, SPOTS[i][1]] : [(0.3 + 0.62 * hash(i, 1, 77)) * A, 0.15 + 0.7 * hash(i, 2, 77)]);
function add(x, y, kind, pos, colour, strength) {
  if (F.n === MAX || strength < 0.01) return;
  F.at.set([x, y, kind, pos], F.n * 4);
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
  for (const a of apps.waiting) add(...spotXY(a.i), 0, 0, a.colour, apps.lit(a));
  leaving = leaving.filter((l) => clock() - l.t0 < 1.2);
  for (const l of leaving) add(...spotXY(l.i), 0, 0, l.colour, 1 - (clock() - l.t0) / 1.2);
  for (const m of apps.messages) add(0, 0, 1, -0.6 + (clock() - m.t0) * SWEEP * A, m.colour, apps.glow(m));
  watchSeen(apps.waiting, (a) => spotXY(a.i), H, 0.09);
}

// The CPU: the folds' phase and warp of every cell worked out once a frame (one
// cell more each way), so a cell's forward differences are its neighbours' values
let G = null;
function cpuFrame({ cols, rows, cw, ch, H: h }) {
  const w = cols + 1, n = w * (rows + 1);
  if (!G || G.n !== n) G = { n, w, ph: new Float32Array(n), wx: new Float32Array(n), wy: new Float32Array(n) };
  for (let r = 0, i = 0; r <= rows; r++)
    for (let c = 0; c <= cols; c++, i++) {
      G.ph[i] = fold(((c + 0.5) * cw) / h, ((r + 0.5) * ch) / h, T);
      G.wx[i] = Wp[0];
      G.wy[i] = Wp[1];
    }
}

// ---- one cell's light (JS); LIGHT_GLSL is the same ----
function light(x, y, pix, o, dir, c, r) {
  const i = r * G.w + c, ph = G.ph[i], wx = G.wx[i], wy = G.wy[i];
  const gx = G.ph[i + 1] - ph, gy = G.ph[i + G.w] - ph;
  dir[0] = -gy / pix[1];
  dir[1] = gx / pix[0];
  const region = smooth(0.3, 0.5, fbm3(0.7 * x + 2 * wx + 3.1, 0.7 * y + 2 * wy - 1.7)); // lit cloth here, dark green there
  const diffuse = 0.5 + 0.5 * Math.sin(ph);
  const spec = Math.max(0, Math.cos(ph - 0.75)) ** 6;
  const thread = 0.5 + 0.5 * Math.cos(ph * 6 + 9 * wy);
  const fine = thread ** 4 * (0.3 + 0.7 * diffuse); // streaks along every fold
  const streak = thread ** 12 * spec;
  const L = (region * (0.32 * diffuse + 0.8 * spec) * (0.8 + 0.35 * fine) + 0.25 * streak) * (1 + 0.8 * F.flash);
  const k = Math.min(1, Math.max(0, (L - 0.6) * 1.2)), hollow = (1 - region) * (0.35 + 0.65 * diffuse) * 0.9;
  for (let c = 0; c < 3; c++) o[c] = (P.line[c] + (P.hi[c] - P.line[c]) * k) * L + P.shade[c] * hollow;
  for (let i = 0; i < F.n; i++) {
    const j = i * 4;
    let m;
    if (F.at[j + 2] < 0.5) {
      const dx = x - F.at[j], dy = y - F.at[j + 1];
      m = Math.exp(-(dx * dx + dy * dy) / 0.02);
    } else m = Math.exp(-(((x * 0.83 - y * 0.55 - F.at[j + 3]) / 0.12) ** 2));
    m *= F.c[j + 3] * (0.25 + spec);
    const mm = Math.min(1, m);
    for (let c = 0; c < 3; c++) o[c] += (F.c[j + c] * (0.3 + 1.1 * L) - o[c]) * mm + F.c[j + c] * 0.1 * m;
  }
}

const LIGHT_GLSL = `
uniform float uFlash;
uniform int uN;
uniform vec2 uDir;
uniform vec4 uAt[${MAX}], uC[${MAX}];
uniform vec3 uLine, uHi, uShade;
const float TAU = 6.2831853;
float fbm3(float x, float y) { return 0.57 * vn(x, y, 3) + 0.29 * vn(2.03 * x + 17.1, 2.03 * y + 3.7, 4) + 0.14 * vn(4.1 * x - 7.3, 4.1 * y + 11.9, 5); }
vec2 gW;
float fold(float x, float y) {
  float wx = fbm3(0.9 * x + uT * 0.01, 0.9 * y), wy = fbm3(0.9 * x + 7.7, 0.9 * y - uT * 0.008);
  gW = vec2(wx, wy);
  return TAU * (3.0 * (x * uDir.x + y * uDir.y + 0.9 * wx) + 0.7 * wy) + sin(uT * 0.12 + y * 2.0) * 0.6;
}
vec3 cellLight(vec2 P, vec2 pix, out vec2 dir) {
  float ph = fold(P.x, P.y);
  vec2 w = gW;
  float gx = fold(P.x + pix.x, P.y) - ph, gy = fold(P.x, P.y + pix.y) - ph;
  dir = vec2(-gy / pix.y, gx / pix.x);
  float region = smoothstep(0.3, 0.5, fbm3(0.7 * P.x + 2.0 * w.x + 3.1, 0.7 * P.y + 2.0 * w.y - 1.7));
  float diffuse = 0.5 + 0.5 * sin(ph);
  float spec = pow(max(0.0, cos(ph - 0.75)), 6.0);
  float thread = 0.5 + 0.5 * cos(ph * 6.0 + 9.0 * w.y);
  float fine = pow(thread, 4.0) * (0.3 + 0.7 * diffuse);
  float streak = pow(thread, 12.0) * spec;
  float L = (region * (0.32 * diffuse + 0.8 * spec) * (0.8 + 0.35 * fine) + 0.25 * streak) * (1.0 + 0.8 * uFlash);
  float hollow = (1.0 - region) * (0.35 + 0.65 * diffuse) * 0.9;
  vec3 o = mix(uLine, uHi, clamp((L - 0.6) * 1.2, 0.0, 1.0)) * L + uShade * hollow;
  for (int i = 0; i < ${MAX}; i++) {
    if (i >= uN) break;
    float m;
    if (uAt[i].z < 0.5) {
      vec2 dd = P - uAt[i].xy;
      m = exp(-dot(dd, dd) / 0.02);
    } else {
      float s = (P.x * 0.83 - P.y * 0.55 - uAt[i].w) / 0.12;
      m = exp(-s * s);
    }
    m *= uC[i].a * (0.25 + spec);
    o += (uC[i].rgb * (0.3 + 1.1 * L) - o) * min(1.0, m) + uC[i].rgb * 0.1 * m;
  }
  return o;
}`;

startSheen({
  label: "Soft folds of satin, emerald where the light catches them and near-black in the hollows, drawn in glowing characters over a soft wash of light.",
  debug: "satin",
  glsl: LIGHT_GLSL,
  light,
  cpuFrame,
  frame,
  layout(dims) {
    const tall = dims.A < 1;
    DX = tall ? 0.96 : 0.55;
    DY = tall ? 0.28 : 0.83;
  },
  bind(gl, u) {
    gl.uniform1f(u.uFlash, F.flash);
    gl.uniform1i(u.uN, F.n);
    gl.uniform2f(u.uDir, DX, DY);
    gl.uniform4fv(u["uAt[0]"], F.at);
    gl.uniform4fv(u["uC[0]"], F.c);
    gl.uniform3fv(u.uLine, P.line);
    gl.uniform3fv(u.uHi, P.hi);
    gl.uniform3fv(u.uShade, P.shade);
  },
  look: { wash: 0.28, wexp: 2.0, wpow: 1.5, lift: 0.7, t0: 0.01, gain: 5.0, base: 2.2 },
  state: () => ({ waiting: apps.waiting.map((a) => ({ source: a.source, at: spotXY(a.i).map((v) => +(v * H).toFixed(0)) })), reactions: F.n }),
});
