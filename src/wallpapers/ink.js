// Ink: colour folded into itself (fields warped by fields warped by fields),
// like ink poured into water or a nebula: a plume at 0.6 of the width with
// bright threads where the folds tighten and soft shading across them. It
// drifts too slowly to see moving, only to notice it has changed. A star
// inside lights the ink round it (`?light=0` off), a faint far veil in a
// cooler colour hangs behind (`?veil=0` off), and planet's stars fill the dark.
// Drawn by sheen.js with characters by brightness, like planet.
// (After docs/ideas/art-wallpapers-mockup.html piece 2 and ink-ascii-mockup.html.)
//
// Reactions: a message is a drop of the app's dye blooming in the folds and
// fading over the afterglow; a waiting app is a small stain of its colour that
// stays until the cursor rests on it 0.8 s; a flash brightens the ink.
//
// The noise is sheen.js's value noise, the same in JS and GLSL. A soft ceiling
// keeps the light inside from blowing bright threads out to white as they
// drift past it.
//
// Options: ?tint=natural|bluegold|red|green ?light=0 ?veil=0 ?debug

import { params, hash } from "./common.js";
import { startSheen, vnq, smooth } from "./sheen.js";
import { watchSeen } from "./techy.js";
import { INK } from "./palettes.js";
import { trackApps, now as clock } from "./waiting.js";

const PAL = INK[params.get("tint")] ?? INK.natural;
const LIGHT = params.get("light") !== "0", VEIL = params.get("veil") !== "0";
const MAX = 8;
const NS = 0.42; // the noise's swing (value noise swings about twice as far as the mock's gradient noise)
const GAIN = 1.6;
const LP = [-0.15, -0.08]; // the light inside, in the plume's own coordinates
const CEIL = 0.9; // the light's soft ceiling on the ink's brightness (a bright thread is about 1)
// waiting apps' stains, from the plume's centre in screen heights
const SPOTS = [[-0.24, -0.2], [0.26, 0.08], [-0.04, 0.29], [0.18, -0.26], [-0.3, 0.12], [0.05, -0.05], [0.32, 0.25], [-0.12, -0.34]];

// the plume's centre (screen heights) and scale: on a portrait screen it is
// centred and smaller, so it fits the width
let A = 16 / 9, H = 900, T = 20, CX = A * 0.6, SC = 1.35;
const spotXY = (i) => {
  const s = i < SPOTS.length ? SPOTS[i] : [0.5 * (hash(i, 1, 41) - 0.5), 0.5 * (hash(i, 2, 41) - 0.5)];
  const k = 1.35 / SC;
  return [Math.min(A * 0.92, Math.max(A * 0.08, CX + s[0] * k)), 0.5 + s[1] * k];
};

// ---- reactions, set each frame for both renderers ----
const apps = trackApps({ onSeen: (a) => leaving.push({ i: a.i, colour: a.base, t0: clock() }) });
let leaving = [];
// at: x, y, kind (0 a stain, 1 a drop), the drop's age; c: rgb, strength
const F = { n: 0, flash: 0, at: new Float32Array(MAX * 4), c: new Float32Array(MAX * 4) };
function add(x, y, kind, age, colour, s) {
  if (F.n === MAX || s < 0.01) return;
  F.at.set([x, y, kind, age], F.n * 4);
  F.c.set([colour[0], colour[1], colour[2], s], F.n * 4);
  F.n++;
}
function frame(t, dims) {
  T = t;
  A = dims.A;
  H = dims.H;
  CX = A < 1 ? A * 0.5 : A * 0.6;
  SC = 1.35 * Math.max(1, 0.85 / A);
  apps.tidy();
  F.n = 0;
  F.flash = apps.flash();
  for (const a of apps.waiting) add(...spotXY(a.i), 0, 0, a.colour, apps.lit(a));
  leaving = leaving.filter((l) => clock() - l.t0 < 1.2);
  for (const l of leaving) add(...spotXY(l.i), 0, 0, l.colour, 1 - (clock() - l.t0) / 1.2);
  for (const m of apps.messages) add(...spotXY(m.i), 1, clock() - m.t0, m.colour, apps.glow(m));
  watchSeen(apps.waiting, (a) => spotXY(a.i), H, 0.05);
}

// ---- one cell's light (JS); LIGHT_GLSL is the same ----
function fbm(x, y, s) {
  let a = 0.5, v = 0;
  for (let i = 0; i < 4; i++) {
    v += a * (vnq(x, y, s + i) * 2 - 1);
    x = x * 2.03 + 1.7;
    y = y * 2.03 + 9.2;
    a *= 0.5;
  }
  return v * NS;
}
const mix3 = (a, b, k, o) => {
  for (let i = 0; i < 3; i++) o[i] = a[i] + (b[i] - a[i]) * k;
  return o;
};
const col = [0, 0, 0], eg = [0, 0, 0];
function ink(x, y, o) {
  const t = T * 0.025;
  const Px = (x - CX) * SC, Py = (y - 0.5) * SC;
  const qx = 2 * fbm(Px + t * 0.6, Py + t * 0.4, 1), qy = 2 * fbm(Px + 5.2 - t * 0.5, Py + 1.3 + t * 0.3, 5);
  const rx = 2 * fbm(Px + 2.2 * qx + 1.7 + t * 0.8, Py + 2.2 * qy + 9.2, 9), ry = 2 * fbm(Px + 2.2 * qx + 8.3, Py + 2.2 * qy + 2.8 - t * 0.7, 13);
  const f = 2 * fbm(Px + 2.2 * rx + t * 0.3, Py + 2.2 * ry, 17);
  const ang = Math.atan2(Py, Px);
  const plume = Math.hypot(Px * 0.8 + 0.25 * rx, Py * 1.15 + 0.25 * ry) - (0.42 + 0.12 * Math.sin(ang * 3 + t * 4 + rx * 2));
  const mask = 1 - smooth(-0.25, 0.12, plume);
  const ql = Math.hypot(qx, qy), rl = Math.hypot(rx, ry);
  const dens = smooth(0, 0.9, f + 0.5 * ql - 0.1) * mask;
  const fil = Math.max(0, 1 - Math.abs(2 * fbm(Px * 1.8 + 1.6 * rx + t, Py * 1.8 + 1.6 * ry, 21)) * 3) ** 14 * (1 - smooth(-0.1, 0.2, plume));
  const edge = Math.exp(-((plume / 0.06) ** 2)) * smooth(0.2, 0.8, rl);
  const dust = smooth(-0.35, 0.1, 2 * fbm(Px * 3 + 1.5 * rx, Py * 3 + 1.5 * ry, 25));
  mix3(PAL.violet, PAL.mag, smooth(0, 0.6, f * 1.6 + 0.25), col);
  mix3(col, PAL.teal, smooth(0.25, 0.9, ql) * 0.75, col);
  mix3(col, PAL.gold, smooth(0.3, 0.75, Math.abs(rx)) * 0.55, col);
  mix3(PAL.teal, PAL.gold, 0.5 + 0.5 * ry, eg);
  const dd = dens ** 2.4 * 1.5, k = (0.25 + 0.75 * dust) * (1 + 1.2 * F.flash) * GAIN;
  for (let c = 0; c < 3; c++) o[c] = (col[c] * dd + (col[c] + (1 - col[c]) * 0.5) * fil * 1.1 + eg[c] * edge * 0.8) * k;
  if (LIGHT) {
    const lx = Px - LP[0], ly = Py - LP[1], d2 = lx * lx + ly * ly;
    const b = 1 + 1.6 * Math.exp(-d2 / 0.05), wh = 0.3 * Math.exp(-d2 / 0.02), Y = (o[0] + o[1] + o[2]) / 3;
    const Yb = Y * b, cap = Y > 1e-4 ? (CEIL * (1 - Math.exp(-Yb / CEIL))) / Yb : 1;
    const star = 1.4 * Math.exp(-d2 / 0.00015) + 0.25 * Math.exp(-d2 / 0.002) + 0.06 * Math.exp(-d2 / 0.02);
    for (let c = 0; c < 3; c++) o[c] = (o[c] + (Y * 1.4 - o[c]) * wh) * b * cap + PAL.core[c] * star;
  }
  for (let i = 0; i < F.n; i++) {
    const j = i * 4, ex = x + (0.09 * rx) / SC - F.at[j], ey = y + (0.09 * ry) / SC - F.at[j + 1];
    const d2 = ex * ex + ey * ey;
    let dye;
    if (F.at[j + 2] < 0.5) dye = Math.exp(-d2 / 0.0016) * F.c[j + 3];
    else {
      const age = F.at[j + 3], rad = 0.03 + 0.13 * smooth(0, 4, age);
      dye = Math.exp(-d2 / (rad * rad)) * F.c[j + 3] * smooth(0, 0.5, age);
    }
    const m = Math.min(1, dye) * 0.85;
    for (let c = 0; c < 3; c++) o[c] += (F.c[j + c] * (0.3 + 1.6 * dens + 1.2 * fil) - o[c]) * m;
  }
}
function light(x, y, pix, o, dir, c, r) {
  ink(x, y, o);
  dir[0] = dir[1] = 0;
  // the far veil: faint, large, cooler, drifting slower than the plume; stars behind it dimmed
  let v = 0;
  if (VEIL) {
    v = smooth(-0.04, 0.22, fbm(x * 0.55 - T * 0.002 + 4.1, y * 0.55 + 0.3, 41)) * smooth(0.05, 0.45, x / A + 0.15);
    for (let k = 0; k < 3; k++) o[k] += PAL.veil[k] * 0.75 * v;
  }
  // stars as planet.js draws them: only in the dark, mostly faint, each twinkling slowly
  if (o[0] + o[1] + o[2] < 0.01 + 0.9 * v && hash(c, r, 900) < 0.004) {
    const st = (0.1 + 0.22 * hash(c, r, 901) ** 2) * (0.75 + 0.25 * Math.sin(T * 0.4 + hash(c, r, 902) * Math.PI * 2)) * (1 + F.flash) * (1 - 0.75 * v);
    o[0] += st;
    o[1] += st;
    o[2] += st * 1.05;
  }
}

const f4 = (v) => v.toFixed(4);
const LIGHT_GLSL = `
uniform float uFlash;
uniform vec2 uPl; // the plume's centre x and scale
uniform int uN;
uniform vec4 uAt[${MAX}], uC[${MAX}];
uniform vec3 uViolet, uMag, uTeal, uGold, uCore, uVeil;
float fbm(float x, float y, int s) {
  float a = 0.5, v = 0.0;
  for (int i = 0; i < 4; i++) { v += a * (vnq(x, y, s + i) * 2.0 - 1.0); x = x * 2.03 + 1.7; y = y * 2.03 + 9.2; a *= 0.5; }
  return v * ${f4(NS)};
}
vec3 ink(vec2 P0) {
  float t = uT * 0.025;
  vec2 P = (P0 - vec2(uPl.x, 0.5)) * uPl.y;
  vec2 q = 2.0 * vec2(fbm(P.x + t * 0.6, P.y + t * 0.4, 1), fbm(P.x + 5.2 - t * 0.5, P.y + 1.3 + t * 0.3, 5));
  vec2 r = 2.0 * vec2(fbm(P.x + 2.2 * q.x + 1.7 + t * 0.8, P.y + 2.2 * q.y + 9.2, 9), fbm(P.x + 2.2 * q.x + 8.3, P.y + 2.2 * q.y + 2.8 - t * 0.7, 13));
  float f = 2.0 * fbm(P.x + 2.2 * r.x + t * 0.3, P.y + 2.2 * r.y, 17);
  float ang = atan(P.y, P.x);
  float plume = length(vec2(P.x * 0.8, P.y * 1.15) + 0.25 * r) - (0.42 + 0.12 * sin(ang * 3.0 + t * 4.0 + r.x * 2.0));
  float mask = 1.0 - smoothstep(-0.25, 0.12, plume);
  float ql = length(q), rl = length(r);
  float dens = smoothstep(0.0, 0.9, f + 0.5 * ql - 0.1) * mask;
  float fil = pow(max(0.0, 1.0 - abs(2.0 * fbm(P.x * 1.8 + 1.6 * r.x + t, P.y * 1.8 + 1.6 * r.y, 21)) * 3.0), 14.0) * (1.0 - smoothstep(-0.1, 0.2, plume));
  float edge = exp(-pow(plume / 0.06, 2.0)) * smoothstep(0.2, 0.8, rl);
  float dust = smoothstep(-0.35, 0.1, 2.0 * fbm(P.x * 3.0 + 1.5 * r.x, P.y * 3.0 + 1.5 * r.y, 25));
  vec3 col = mix(uViolet, uMag, smoothstep(0.0, 0.6, f * 1.6 + 0.25));
  col = mix(col, uTeal, smoothstep(0.25, 0.9, ql) * 0.75);
  col = mix(col, uGold, smoothstep(0.3, 0.75, abs(r.x)) * 0.55);
  vec3 eg = mix(uTeal, uGold, 0.5 + 0.5 * r.y);
  vec3 o = (col * pow(dens, 2.4) * 1.5 + mix(col, vec3(1.0), 0.5) * fil * 1.1 + eg * edge * 0.8) * (0.25 + 0.75 * dust) * (1.0 + 1.2 * uFlash) * ${f4(GAIN)};
${LIGHT ? `  {
    vec2 l = P - vec2(${f4(LP[0])}, ${f4(LP[1])}); float d2 = dot(l, l);
    float b = 1.0 + 1.6 * exp(-d2 / 0.05), wh = 0.3 * exp(-d2 / 0.02), Y = (o.r + o.g + o.b) / 3.0;
    float Yb = Y * b, cap = Y > 1e-4 ? ${f4(CEIL)} * (1.0 - exp(-Yb / ${f4(CEIL)})) / Yb : 1.0;
    float star = 1.4 * exp(-d2 / 0.00015) + 0.25 * exp(-d2 / 0.002) + 0.06 * exp(-d2 / 0.02);
    o = mix(o, vec3(Y * 1.4), wh) * b * cap + uCore * star;
  }` : ""}
  for (int i = 0; i < ${MAX}; i++) {
    if (i >= uN) break;
    vec2 e = P0 + 0.09 * r / uPl.y - uAt[i].xy;
    float d2 = dot(e, e), dye;
    if (uAt[i].z < 0.5) dye = exp(-d2 / 0.0016) * uC[i].a;
    else { float age = uAt[i].w, rad = 0.03 + 0.13 * smoothstep(0.0, 4.0, age); dye = exp(-d2 / (rad * rad)) * uC[i].a * smoothstep(0.0, 0.5, age); }
    o += (uC[i].rgb * (0.3 + 1.6 * dens + 1.2 * fil) - o) * min(1.0, dye) * 0.85;
  }
  return o;
}
vec3 cellLight(vec2 P, vec2 pix, out vec2 dir) {
  vec3 o = ink(P);
  dir = vec2(0.0);
  ivec2 cr = ivec2(floor(P / pix));
  float v = 0.0;
${VEIL ? `  v = smoothstep(-0.04, 0.22, fbm(P.x * 0.55 - uT * 0.002 + 4.1, P.y * 0.55 + 0.3, 41)) * smoothstep(0.05, 0.45, P.x / uA + 0.15);
  o += uVeil * 0.75 * v;` : ""}
  if (o.r + o.g + o.b < 0.01 + 0.9 * v && hash3(cr.x, cr.y, 900) < 0.004) {
    float h1 = hash3(cr.x, cr.y, 901), st = (0.1 + 0.22 * h1 * h1) * (0.75 + 0.25 * sin(uT * 0.4 + hash3(cr.x, cr.y, 902) * 6.2831853)) * (1.0 + uFlash) * (1.0 - 0.75 * v);
    o += vec3(st, st, st * 1.05);
  }
  return o;
}`;

startSheen({
  label: "Colour folded into itself like ink in water, lit from inside, drawn in glowing characters on black among faint stars.",
  debug: "ink",
  glsl: LIGHT_GLSL,
  light,
  frame,
  bind(gl, u) {
    gl.uniform1f(u.uFlash, F.flash);
    gl.uniform2f(u.uPl, CX, SC);
    gl.uniform1i(u.uN, F.n);
    gl.uniform4fv(u["uAt[0]"], F.at);
    gl.uniform4fv(u["uC[0]"], F.c);
    gl.uniform3fv(u.uViolet, PAL.violet);
    gl.uniform3fv(u.uMag, PAL.mag);
    gl.uniform3fv(u.uTeal, PAL.teal);
    gl.uniform3fv(u.uGold, PAL.gold);
    gl.uniform3fv(u.uCore, PAL.core);
    gl.uniform3fv(u.uVeil, PAL.veil);
  },
  look: { ramp: ".:-=+*#%@", wash: 0.4, wexp: 1.5, wpow: 1.0, lift: 0, t0: 0, gain: 0, base: 1.2, dice: 0.2 },
  state: () => ({ waiting: apps.waiting.map((a) => ({ source: a.source, at: spotXY(a.i).map((v) => +(v * H).toFixed(0)) })), reactions: F.n }),
});
