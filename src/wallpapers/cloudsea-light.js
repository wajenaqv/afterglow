// Cloud sea's light: the scene maths shared by both of its looks (cloudsea.js
// picks one). The glow left behind after the sun has set, seen from high above
// a rolling sea of cloud. A band of light lies along the horizon and fades up
// into night, streaks of high cloud catch it, and the swells below are lit from
// behind: a bright rim along each crest, the face towards you in shade, cooler
// and darker the farther from the glow. The sea drifts slowly towards you.
//
// The sea is rows of swells, far to near. Each row is a profile of crest
// heights (a share of how far below the horizon the row sits, so near rows are
// big and far rows small); a pixel belongs to the nearest row whose crest is
// above it.
//
// One piece of maths, twice: `seaLight` (JS, the CPU renderers) and SEA_GLSL
// (the GPU renderers) are the same, line for line. Keep them in step.
//
// Besides the colour, seaLight leaves a few parts of the light in EX (GLSL:
// exRim, exSpark, exUp, exSky) for the glow look: the crest's rim, the light
// running over it, and how high up the sky the point is.
//
// Reactions (signals.rs): a pulse sends a wave of the app's colour rolling in
// from the horizon, lighting each crest as it passes, then fading slowly like
// the afterglow it is named for; a flash brightens the sky for a moment.

import { hash, params, onReaction } from "./common.js";
import { CLOUDS } from "./palettes.js";

const reducedMotion = !params.has("still") && matchMedia("(prefers-reduced-motion: reduce)").matches;
const TAU = Math.PI * 2;
export const HZ = 0.4; // the horizon, as a fraction of the screen's height
export const SUN_X = 0.62; // where the glow is strongest across the screen
// The violet night view is the look, so it holds still by default; ?dusk= picks
// another moment and ?cycle= brings back the slow cooling and return.
const CYCLE = Math.max(20, parseFloat(params.get("cycle")) || 1500);
const FIXED = params.has("dusk") ? Math.min(1, Math.max(0, parseFloat(params.get("dusk")) || 0)) : params.has("cycle") ? null : 0.15;

// The glow's colour at night, in the middle and when bright, and the shade in
// the valleys, per palette: palettes.js CLOUDS
const SET = CLOUDS[params.get("tint")] ?? CLOUDS.natural;
export const AMBIENT = SET.amb;
const [C_NIGHT, C_MID, C_BRIGHT] = SET.glow;

export const smoothstep = (a, b, v) => {
  const t = Math.min(1, Math.max(0, (v - a) / (b - a)));
  return t * t * (3 - 2 * t);
};
const mix = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
// smooth 2D value noise
function vn(x, z, s) {
  const i = Math.floor(x), j = Math.floor(z);
  const fx = x - i, fz = z - j;
  const u = fx * fx * (3 - 2 * fx), v = fz * fz * (3 - 2 * fz);
  const a = hash(i, j, s), b = hash(i + 1, j, s), c = hash(i, j + 1, s), d = hash(i + 1, j + 1, s);
  return a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v;
}

// the glow's state at time t: how bright (D: 1 bright, 0 night), its colour, its strength
export const DUSK = { t: -1, D: 1, GC: C_BRIGHT, K: 1 };
export function setDusk(t) {
  if (t === DUSK.t) return;
  DUSK.t = t;
  const D = FIXED ?? 0.25 + 0.75 * (0.5 + 0.5 * Math.cos((t * TAU) / CYCLE)); // never fully dark: even the night end keeps a faint glow
  DUSK.D = D;
  DUSK.GC = D < 0.5 ? mix(C_NIGHT, C_MID, D / 0.5) : mix(C_MID, C_BRIGHT, (D - 0.5) / 0.5);
  DUSK.K = 0.5 + 0.8 * D;
}

// ---- the sea ----
export const ROWS = [];
for (let d = 0.006; d < 0.62; d *= 1.07) ROWS.push(d);
export const WB = 2.6; // swell width: one unit of a row's profile spans d / WB across
// crest height of row j at u (a share of the row's distance below the horizon);
// du is how much of the profile one pixel spans, to fade the finer octave
function profile(j, u, du) {
  const k1 = 1 - smoothstep(0.15, 0.45, du * 2.1);
  const n = 0.65 * vn(u * 0.9, j * 4.7, 11) + 0.35 * (0.5 + (vn(u * 2.3 + 5.1, j * 3.1, 13) - 0.5) * k1);
  return 0.04 + 0.26 * Math.pow(smoothstep(0.2, 0.85, n), 1.1);
}

// ---- reactions ----
export const PULSES = []; // { col, at, life }
export const TRAVEL = 3; // seconds for a pulse's wave to cross the sea
export const MAX_PULSES = 4;
// flashGain: how strongly a flash lights the scene (the glow look's wash
// carries it everywhere, so it uses less)
export const REACT = { now: 20, flashAt: -1e9, flashGain: 1 };
onReaction((r) => {
  if (reducedMotion) return;
  if (r.type === "pulse" && Array.isArray(r.colour)) {
    PULSES.push({ col: r.colour.map((v) => v / 255), at: REACT.now, life: Math.max(5, (r.afterglow || 4) + 3) });
    if (PULSES.length > MAX_PULSES) PULSES.shift();
  } else if (r.type === "flash") REACT.flashAt = REACT.now;
});
export const flashAmt = (t) => Math.max(0, 1 - (t - REACT.flashAt) / 0.7);
const flashLight = (t) => flashAmt(t) * REACT.flashGain;
// the wave and the fading tint a pulse leaves on the crests (d: the row's distance, rim: 0..1 on its crest)
function pulseAt(t, d, rim, out) {
  for (const p of PULSES) {
    const age = t - p.at;
    if (age < 0 || age > p.life) continue;
    const fade = Math.pow(1 - age / p.life, 1.6);
    const front = Math.min(1, age / TRAVEL);
    const dF = ROWS[0] * Math.pow(ROWS[ROWS.length - 1] / ROWS[0], front);
    const w = Math.exp(-((Math.log(d / dF) / 0.3) ** 2)) * (age < TRAVEL + 0.8 ? 1 : 0.6);
    const v = (w * (0.3 + 1.5 * rim) + rim * 0.2 * smoothstep(0.1, 1, front)) * fade;
    out[0] += p.col[0] * v;
    out[1] += p.col[1] * v;
    out[2] += p.col[2] * v;
  }
}
// the horizon line takes a pulse's colour too
function skyPulse(t, y, out) {
  const line = Math.exp(-Math.abs(y - HZ) * 45);
  for (const p of PULSES) {
    const age = t - p.at;
    if (age < 0 || age > p.life) continue;
    const v = line * Math.pow(1 - age / p.life, 1.3) * 0.45 * smoothstep(0, 0.6, age);
    out[0] += p.col[0] * v;
    out[1] += p.col[1] * v;
    out[2] += p.col[2] * v;
  }
}

// parts of the light at the last point seaLight looked at (the glow look uses them)
export const EX = { rim: 0, spark: 0, up: 0, sky: true };

// the sea's light at (x, y), or false when the pixel is above every crest
function billow(x, y, A, t, out, pix) {
  const { D, GC, K } = DUSK;
  const dxs = x - A / 2;
  const near = Math.exp(-Math.abs(x - A * SUN_X) / 0.55);
  const drift = t * 0.12;
  for (let j = ROWS.length - 1; j >= 0; j--) {
    const d = ROWS[j];
    const base = HZ + d;
    const u = (dxs / d) * WB + drift + j * 13.7;
    const du = (pix / d) * WB;
    const h = profile(j, u, du) * d;
    const top = base - h;
    if (y < top) continue;
    const s = (base - y) / h; // 1 at the crest, 0 at the foot
    const slope = (profile(j, u + 0.05, du) - profile(j, u - 0.05, du)) * 10;
    // the flank turned towards the glow catches more of it
    const side = Math.min(1, Math.max(0, 0.5 - slope * (x < A * SUN_X ? -1 : 1) * 0.9));
    const rim = Math.exp(-(y - top) / (0.006 + 0.05 * d));
    const face = Math.min(1, Math.max(0, s));
    const amb = 0.5 + 0.5 * D;
    const az = 0.25 + 0.9 * near;
    // light running over the crests
    const shimmer = smoothstep(0.55, 0.85, vn(u * 2.2 - t * 0.35, j * 1.7 + t * 0.25, 15)) * rim * (0.1 + 0.4 * near);
    const lit = Math.max(0, (0.1 * face + 0.3 * (side - 0.5) * face) * az + rim * (0.3 + 0.9 * near) + shimmer - 0.2 * smoothstep(0, -0.6, s));
    // the shade between the crests is cool, the lit parts take the glow's colour
    const cool = 1 - (1 - near) * (1 - rim) * 0.35;
    let r = AMBIENT[0] * amb * cool + GC[0] * K * lit;
    let g = AMBIENT[1] * amb * cool + GC[1] * K * lit;
    let b = AMBIENT[2] * amb * cool + GC[2] * K * lit;
    // far rows melt into the glow along the horizon
    const hz = Math.exp(-d / 0.05) * 0.85;
    const hg = Math.min(1, 0.3 + 0.7 * near);
    out[0] = r + (GC[0] * K * 0.65 * hg - r) * hz;
    out[1] = g + (GC[1] * K * 0.65 * hg - g) * hz;
    out[2] = b + (GC[2] * K * 0.4 * hg - b) * hz;
    pulseAt(t, d, rim, out);
    EX.rim = rim * (1 - hz);
    EX.spark = shimmer * (1 - hz);
    return true;
  }
  return false;
}

/** The light at screen point (x, y) (y down, 0..1; x across in screen heights);
 *  pix is how wide one cell is, in screen heights. stars: draw the stars into
 *  the light (the old look) or leave them to the renderer (the glow look) */
export function seaLight(x, y, A, t, out, pix = 0.006, stars = true) {
  setDusk(t);
  const { D, GC, K } = DUSK;
  EX.rim = 0;
  EX.spark = 0;
  EX.up = 0;
  EX.sky = false;
  if (!(y > HZ && billow(x, y, A, t, out, pix))) {
    // sky: the glow along the horizon, fading up to deep blue-black. No sun.
    const toSun = Math.hypot((x - A * SUN_X) * 0.5, (y - HZ) * 2.0); // wide across, tight up
    const glow = Math.exp(-toSun * 2.6);
    const up = Math.max(0, HZ - y) / HZ; // 0 at the horizon, 1 at the top
    const top = [0.02 + 0.02 * D, 0.025 + 0.02 * D, 0.07 + 0.03 * (1 - D)];
    const base = mix(GC, top, Math.min(1, Math.pow(up, 0.5) * 1.1));
    const band = (0.18 + 1.2 * glow) * K;
    const line = Math.exp(-Math.abs(y - HZ) * 70) * glow * 1.5 * K; // the thin bright line where the glow meets the sea
    // streaks of high cloud catching the glow, stronger on the glow's side
    const wide = Math.exp(-Math.abs(x - A * SUN_X) * 0.9);
    const streak = smoothstep(0.55, 0.92, vn(x * 2.2 + t * 0.02, y * 34, 21)) * Math.exp(-up * 2.4) * wide * K * 0.9;
    out[0] = base[0] * band + GC[0] * (line + streak);
    out[1] = base[1] * band + GC[1] * (line + streak);
    out[2] = base[2] * band + GC[2] * (line + streak);
    EX.up = up;
    EX.sky = true;
    // stars come out as the glow cools
    const gx = Math.floor(x * 280), gy = Math.floor(y * 280);
    if (stars && up > 0.3 && hash(gx, gy, 9) < 0.0012 + 0.003 * (1 - D)) {
      const s = (0.1 + 0.2 * (1 - D)) * (0.6 + 0.4 * Math.sin(t * 2 + hash(gx, gy, 10) * 6.283));
      out[0] += s;
      out[1] += s;
      out[2] += s;
    }
  }
  if (y <= HZ + 0.02) skyPulse(t, y, out);
  const f = flashLight(t);
  if (f > 0) {
    const k = 0.35 * f * f;
    out[0] += GC[0] * k;
    out[1] += GC[1] * k;
    out[2] += GC[2] * k;
  }
}

// ---- the same maths in GLSL ----
// Needs no uniforms of its own beyond these; seaLight(x, y, pix) returns the
// colour and sets exRim, exSpark, exUp, exSky. uStars: 1 draws the stars into
// the light (the old look), 0 leaves them out.
export const f1 = (v) => v.toFixed(5);
export const SEA_GLSL = `
uniform float uT, uA, uD, uK, uFlash, uStars;
uniform vec3 uGC;
uniform vec4 uPulse[${MAX_PULSES}]; // rgb, age in seconds (< 0: none)
uniform float uLife[${MAX_PULSES}];
const float HZ = ${f1(HZ)};
const float SUN_X = ${f1(SUN_X)};
const float WB = ${f1(WB)};
const float R0 = ${f1(ROWS[0])};
const float RN = ${f1(ROWS[ROWS.length - 1])};
const int NROWS = ${ROWS.length};
const float TRAVEL = ${f1(TRAVEL)};
const vec3 AMBIENT = vec3(${AMBIENT.map(f1).join(", ")});
float exRim, exSpark, exUp;
bool exSky;
float hash3(int x, int y, int z) {
  uint h = uint(x) * 374761393u + uint(y) * 668265263u + uint(z) * 2147483647u;
  h = (h ^ (h >> 13u)) * 1274126177u;
  h = h ^ (h >> 16u);
  return float(h) / 4294967296.0;
}
float vn(float x, float z, int s) {
  int i = int(floor(x)), j = int(floor(z));
  float fx = x - floor(x), fz = z - floor(z);
  float u = fx * fx * (3.0 - 2.0 * fx), v = fz * fz * (3.0 - 2.0 * fz);
  float a = hash3(i, j, s), b = hash3(i + 1, j, s), c = hash3(i, j + 1, s), d = hash3(i + 1, j + 1, s);
  return a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v;
}
float profile(int j, float u, float du) {
  float k1 = 1.0 - smoothstep(0.15, 0.45, du * 2.1);
  float n = 0.65 * vn(u * 0.9, float(j) * 4.7, 11) + 0.35 * (0.5 + (vn(u * 2.3 + 5.1, float(j) * 3.1, 13) - 0.5) * k1);
  return 0.04 + 0.26 * pow(smoothstep(0.2, 0.85, n), 1.1);
}
void pulseAt(float d, float rim, inout vec3 o) {
  for (int i = 0; i < ${MAX_PULSES}; i++) {
    float age = uPulse[i].a;
    if (uLife[i] <= 0.0 || age < 0.0 || age > uLife[i]) continue;
    float fade = pow(1.0 - age / uLife[i], 1.6);
    float front = min(1.0, age / TRAVEL);
    float dF = R0 * pow(RN / R0, front);
    float lg = log(d / dF) / 0.3;
    float w = exp(-lg * lg) * (age < TRAVEL + 0.8 ? 1.0 : 0.6);
    float v = (w * (0.3 + 1.5 * rim) + rim * 0.2 * smoothstep(0.1, 1.0, front)) * fade;
    o += uPulse[i].rgb * v;
  }
}
bool billow(float x, float y, float pix, out vec3 o) {
  float dxs = x - uA / 2.0;
  float near = exp(-abs(x - uA * SUN_X) / 0.55);
  float drift = uT * 0.12;
  for (int j = NROWS - 1; j >= 0; j--) {
    float d = R0 * pow(RN / R0, float(j) / float(NROWS - 1));
    float base = HZ + d;
    float u = dxs / d * WB + drift + float(j) * 13.7;
    float du = pix / d * WB;
    float h = profile(j, u, du) * d;
    float top = base - h;
    if (y < top) continue;
    float s = (base - y) / h;
    float slope = (profile(j, u + 0.05, du) - profile(j, u - 0.05, du)) * 10.0;
    float side = clamp(0.5 - slope * (x < uA * SUN_X ? -1.0 : 1.0) * 0.9, 0.0, 1.0);
    float rim = exp(-(y - top) / (0.006 + 0.05 * d));
    float face = clamp(s, 0.0, 1.0);
    float amb = 0.5 + 0.5 * uD;
    float az = 0.25 + 0.9 * near;
    float shimmer = smoothstep(0.55, 0.85, vn(u * 2.2 - uT * 0.35, float(j) * 1.7 + uT * 0.25, 15)) * rim * (0.1 + 0.4 * near);
    float lit = max(0.0, (0.1 * face + 0.3 * (side - 0.5) * face) * az + rim * (0.3 + 0.9 * near) + shimmer - 0.2 * smoothstep(0.0, -0.6, s));
    float cool = 1.0 - (1.0 - near) * (1.0 - rim) * 0.35;
    vec3 c = AMBIENT * amb * cool + uGC * uK * lit;
    float hz = exp(-d / 0.05) * 0.85;
    float hg = min(1.0, 0.3 + 0.7 * near);
    vec3 haze = uGC * uK * vec3(0.65, 0.65, 0.4) * hg;
    o = c + (haze - c) * hz;
    pulseAt(d, rim, o);
    exRim = rim * (1.0 - hz);
    exSpark = shimmer * (1.0 - hz);
    return true;
  }
  return false;
}
vec3 seaLight(float x, float y, float pix) {
  vec3 col;
  exRim = 0.0;
  exSpark = 0.0;
  exUp = 0.0;
  exSky = false;
  if (!(y > HZ && billow(x, y, pix, col))) {
    float toSun = length(vec2((x - uA * SUN_X) * 0.5, (y - HZ) * 2.0));
    float glow = exp(-toSun * 2.6);
    float up = max(0.0, HZ - y) / HZ;
    vec3 top = vec3(0.02 + 0.02 * uD, 0.025 + 0.02 * uD, 0.07 + 0.03 * (1.0 - uD));
    vec3 base = mix(uGC, top, min(1.0, pow(up, 0.5) * 1.1));
    float band = (0.18 + 1.2 * glow) * uK;
    float line = exp(-abs(y - HZ) * 70.0) * glow * 1.5 * uK;
    float wide = exp(-abs(x - uA * SUN_X) * 0.9);
    float streak = smoothstep(0.55, 0.92, vn(x * 2.2 + uT * 0.02, y * 34.0, 21)) * exp(-up * 2.4) * wide * uK * 0.9;
    col = base * band + uGC * (line + streak);
    exUp = up;
    exSky = true;
    int gx = int(floor(x * 280.0)), gy = int(floor(y * 280.0));
    if (uStars > 0.5 && up > 0.3 && hash3(gx, gy, 9) < 0.0012 + 0.003 * (1.0 - uD)) {
      float s = (0.1 + 0.2 * (1.0 - uD)) * (0.6 + 0.4 * sin(uT * 2.0 + hash3(gx, gy, 10) * 6.283));
      col += vec3(s);
    }
  }
  if (y <= HZ + 0.02) {
    float line = exp(-abs(y - HZ) * 45.0);
    for (int i = 0; i < ${MAX_PULSES}; i++) {
      float age = uPulse[i].a;
      if (uLife[i] <= 0.0 || age < 0.0 || age > uLife[i]) continue;
      col += uPulse[i].rgb * (line * pow(1.0 - age / uLife[i], 1.3) * 0.45 * smoothstep(0.0, 0.6, age));
    }
  }
  col += uGC * (0.35 * uFlash * uFlash);
  return col;
}`;

// SEA_GLSL's uniforms for the moment t, A the screen's width in heights
const pulseU = new Float32Array(MAX_PULSES * 4), lifeU = new Float32Array(MAX_PULSES);
export function bindSea(gl, u, t, A, stars) {
  setDusk(t);
  const { D, GC, K } = DUSK;
  gl.uniform1f(u.uT, t);
  gl.uniform1f(u.uA, A);
  gl.uniform1f(u.uD, D);
  gl.uniform1f(u.uK, K);
  gl.uniform1f(u.uStars, stars ? 1 : 0);
  gl.uniform1f(u.uFlash, flashLight(t));
  gl.uniform3f(u.uGC, GC[0], GC[1], GC[2]);
  pulseU.fill(0);
  lifeU.fill(1);
  for (let i = 0; i < MAX_PULSES; i++) {
    const p = PULSES[i];
    pulseU[i * 4 + 3] = -1;
    if (!p) continue;
    pulseU.set([p.col[0], p.col[1], p.col[2], t - p.at], i * 4);
    lifeU[i] = p.life;
  }
  gl.uniform4fv(u["uPulse[0]"] ?? u.uPulse, pulseU);
  gl.uniform1fv(u["uLife[0]"] ?? u.uLife, lifeU);
}
