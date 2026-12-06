// Planet: one glowing ringed planet, made of specks of light. Two colours, top
// to bottom like the logo's fade; the globe turns slowly, the rings' dust goes
// round (faster inside), the planet's shadow falls across the rings, and a thin
// glow round the globe breaks up into specks.
//
// Everything is worked out per character cell (no particles): the cell's ray
// meets the globe (a sphere) and the ring plane, and the "specks" are a fine
// noise fixed to the turning surface and to lanes of the rings. Drawn by
// sheen.js in its brightness-ramp mode: a character by how bright the cell is,
// faint light breaking up, a soft wash behind.
//
// Three ways of lighting it (?look=):
//   rim       a dark globe with a glowing edge, like an atmosphere catching the light
//   lantern   the globe glows from inside, brightest in the middle, in soft bands
//   crescent  lit from behind: a thin bright crescent, the rings cut by a wide shadow
//
// Reactions: a message's colour runs outward through the rings while the glow
// round the globe takes it, then fades; every waiting app lights one lane of
// the rings in its colour, or is a small moon going slowly round the planet when
// there are no rings (rest the cursor on it 0.8 s to mark it seen); a flash
// brightens everything.
//
// Options: ?look=rim|lantern|crescent ?rings=0 ?tint=natural|cool|warm|grey|green ?debug

import { params, hash, pointer } from "./common.js";
import { startSheen, vn, smooth, f1 } from "./sheen.js";
import { watchSeen } from "./techy.js";
import { PLANET } from "./palettes.js";
import { trackApps, now as clock } from "./waiting.js";

const P = PLANET[params.get("tint")] ?? PLANET.natural;
const LOOK = ["lantern", "crescent"].includes(params.get("look")) ? params.get("look") : "rim";
const LANTERN = LOOK === "lantern", CRESCENT = LOOK === "crescent";
const RINGS = params.get("rings") !== "0";
// how a waiting app shows: a lane of the rings in its colour (owner picked it over moons and
// bands of the globe, 2026-12-03); moons without rings. ?lanterns=moon|band: the others, by URL only
const LANT = ["moon", "band"].includes(params.get("lanterns")) ? params.get("lanterns") : "ringlet";
const RINGLETS = [1.99, 1.4, 1.72, 2.15, 1.58, 1.86, 2.24, 1.32]; // in globe radii; the first fills the dark gap
const BANDS = [0.3, -0.15, 0.7, -0.5, 0.05, 0.95, -0.8, 0.5]; // latitudes, rad
const TAU = Math.PI * 2;
const MAX = 12;

// the globe's radius (in units of BASE), its tilt towards us and its roll
const RR = 0.9, INCL = (22 * Math.PI) / 180, ROLL = (-16 * Math.PI) / 180;
const SPIN = 0.045; // the globe's turning, rad/s
const ORBIT = 0.11; // the rings' dust at one globe radius, rad/s (slower further out)
const MOON = 0.02; // the moons: slow, so a cursor can rest on one
// planet space to the screen's (x right, y up, z towards us): tilt about x, then roll about z
const tilted = (roll) => {
  const ca = Math.cos(INCL), sa = Math.sin(INCL), cb = Math.cos(roll), sb = Math.sin(roll);
  return [cb, -sb * ca, sb * sa, sb, cb * ca, -cb * sa, 0, sa, ca];
};
const M = tilted(ROLL);
// On a tall screen the moons' orbit stands upright (a quarter turn from the rings'): in the ring plane it would leave the screen at both sides
const M_TALL = tilted(ROLL + Math.PI / 2);
// where the light comes from
const L = LANTERN ? [-0.3, 0.3, 0.9] : CRESCENT ? [-0.655, 0.702, -0.281] : [-0.56, 0.36, 0.75];
const AURA = LANTERN ? 0.7 : CRESCENT ? 0.5 : 1;
const RING = CRESCENT ? 1.3 : 1.05; // the rings' brightness

let A = 16 / 9, H = 900, T = 20;
let CX = 0.89, CY = 0.46, BASE = 0.25, GF = 30; // the centre and size (screen heights), specks per globe radius
let CS = 1, SN = 0, TR = 20;

// ---- reactions, set each frame for both renderers ----
const apps = trackApps({ onSeen: (a) => leaving.push({ i: a.i, colour: a.base, t0: clock() }) });
let leaving = [];
// at: x, y, kind (0 a moon, 1 a message running out through the rings, 2 a ringlet, 3 a band), its radius or latitude; c: rgb, strength
const F = { n: 0, flash: 0, at: new Float32Array(MAX * 4), c: new Float32Array(MAX * 4), tint: new Float32Array(4) };
// moon i: its place on the screen (screen heights). Orbits wide enough never to pass behind the globe
function moonXY(i, t = T) {
  const rr = RR * (2.75 + 0.22 * (i % 4)), a = 1 + i * 2.4 + t * MOON * (1 - 0.12 * (i % 4));
  const x = rr * Math.cos(a), z = rr * Math.sin(a);
  const m = A < 1 ? M_TALL : M;
  return [CX + (m[0] * x + m[2] * z) * BASE, CY - (m[3] * x + m[5] * z) * BASE];
}
// a waiting app's light, by the way chosen
function addApp(i, colour, strength) {
  if (LANT === "ringlet" && RINGS) add(0, 0, 2, RINGLETS[i % 8], colour, strength);
  else if (LANT === "band") add(0, 0, 3, BANDS[i % 8], colour, strength);
  else add(...moonXY(i), 0, 0, colour, strength);
}
// is the cursor on app i's light? (the same geometry as light())
function cursorOn(i) {
  const x = pointer.x / H, y = pointer.y / H;
  const qx = (x - CX) / BASE, qy = (CY - y) / BASE, d2 = qx * qx + qy * qy;
  if (LANT === "ringlet" && RINGS) {
    const z = -(M[1] * qx + M[4] * qy) / M[7];
    if (z < 0 && d2 < 0.97 * RR * RR) return false;
    const rr = Math.hypot(M[0] * qx + M[3] * qy + M[6] * z, M[2] * qx + M[5] * qy + M[8] * z) / RR;
    return Math.abs(rr - RINGLETS[i % 8]) < 0.09;
  }
  if (LANT === "band") {
    if (d2 >= RR * RR) return false;
    const nx = qx / RR, ny = qy / RR, nz = Math.sqrt(1 - d2 / (RR * RR));
    return Math.abs(Math.asin(M[1] * nx + M[4] * ny + M[7] * nz) - BANDS[i % 8]) < 0.14;
  }
  const [mx, my] = moonXY(i);
  return Math.hypot(x - mx, y - my) < 0.05;
}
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
  CX = A / 2;
  BASE = 0.25 * Math.min(A * 0.9, 1.15);
  GF = ((RR * BASE * H) / dims.ch) * 1.3;
  const a = (t * SPIN) % TAU;
  CS = Math.cos(a);
  SN = Math.sin(a);
  TR = t % 4096; // the rings' clock, kept small so the GPU's floats and JS agree
  apps.tidy();
  F.n = 0;
  F.flash = apps.flash();
  F.tint.fill(0);
  for (const w of apps.waiting) addApp(w.i, w.colour, apps.lit(w));
  leaving = leaving.filter((l) => clock() - l.t0 < 1.2);
  for (const l of leaving) addApp(l.i, l.colour, 1 - (clock() - l.t0) / 1.2);
  for (const m of apps.messages) {
    const u = (clock() - m.t0) / 3.2;
    if (u < 1.3) add(0, 0, 1, 1.0 + 1.5 * u, m.colour, 1);
    const k = 0.4 * apps.glow(m);
    if (k > F.tint[3]) F.tint.set([m.colour[0], m.colour[1], m.colour[2], k]);
  }
  watchSeen(apps.waiting, (w) => (pointer.on && cursorOn(w.i) ? [pointer.x / H, pointer.y / H] : [9, 9]), H, 0.05);
}

// ---- one cell's light (JS); LIGHT_GLSL is the same ----
function light(x, y, pix, o, dir, c, r) {
  dir[0] = dir[1] = 0;
  const qx = (x - CX) / BASE, qy = (CY - y) / BASE, d2 = qx * qx + qy * qy;
  const fl = 1 + 0.8 * F.flash, ti = F.tint[3];
  let cr = 0, cg = 0, cb = 0;
  if (d2 < RR * RR) {
    // the globe: the point of the sphere this cell sees
    const nx = qx / RR, ny = qy / RR, nz = Math.sqrt(1 - d2 / (RR * RR));
    const lit = Math.max(0, nx * L[0] + ny * L[1] + nz * L[2]);
    const lx = M[0] * nx + M[3] * ny + M[6] * nz, ly = M[1] * nx + M[4] * ny + M[7] * nz, lz = M[2] * nx + M[5] * ny + M[8] * nz;
    const sx = lx * CS + lz * SN, sz = lz * CS - lx * SN; // turned back to where this point was at the start
    const bn = 0.5 * (vn(2 * sx + 7, 5 * ly + 3, 3) + vn(2 * sz + 3, 5 * ly + 9, 4));
    const lat = Math.asin(Math.max(-1, Math.min(1, ly))), band = 0.5 + 0.5 * Math.sin(lat * 9 + 3.2 * bn);
    const g1 = 0.5 * (vn(sx * GF + 31, ly * GF, 5) + vn(sz * GF + 11, ly * GF + 5, 6)), gr = 0.3 + 3.6 * g1 * g1; // the specks
    const f = LANTERN
      ? (0.08 + 0.62 * nz ** 1.6) * (0.62 + 0.38 * band) + 0.26 * (1 - nz) ** 4
      : CRESCENT
        ? 0.015 + 1.5 * lit ** 0.75 * (0.7 + 0.3 * band) + 0.3 * (1 - nz) ** 5 * smooth(-0.5, 0.3, nx * L[0] + ny * L[1])
        : 0.045 + 0.12 * lit * (0.6 + 0.4 * band) + 1.9 * (1 - nz) ** 3.2 * (0.42 + 0.58 * lit ** 0.6);
    const q = Math.max(0, Math.min(1, 0.5 - 0.5 * ny + 0.12 * (band - 0.5))), ta = 0.25 * ti, w = f * gr * fl * (1 + ta);
    cr = (P.a[0] + (P.b[0] - P.a[0]) * q) * (1 - ta) + F.tint[0] * ta;
    cg = (P.a[1] + (P.b[1] - P.a[1]) * q) * (1 - ta) + F.tint[1] * ta;
    cb = (P.a[2] + (P.b[2] - P.a[2]) * q) * (1 - ta) + F.tint[2] * ta;
    cr *= w; cg *= w; cb *= w;
    for (let i = 0; i < F.n; i++) {
      const j = i * 4;
      if (F.at[j + 2] < 2.5) continue;
      // a waiting app's band: its own light, so it shows on the dark side too
      const p = Math.exp(-(((lat - F.at[j + 3]) / 0.08) ** 2)), pm = 0.85 * p * Math.min(1, F.c[j + 3]), e = 0.8 * p * F.c[j + 3] * gr * fl * (0.45 + 0.55 * nz);
      cr = cr * (1 - pm) + F.c[j] * e; cg = cg * (1 - pm) + F.c[j + 1] * e; cb = cb * (1 - pm) + F.c[j + 2] * e;
    }
  } else if (d2 < 2.25 * RR * RR) {
    // the glow just outside the globe, stronger towards the light
    const d = Math.sqrt(d2) / RR, lit = Math.max(0, (qx * L[0] + qy * L[1]) / (d * RR));
    const ta = Math.min(1, 1.6 * ti);
    const w = AURA * 1.1 * Math.exp(-(d - 1) / 0.06) * (0.25 + 0.75 * lit ** 0.7) * (0.4 + 1.2 * hash(c, r, 12)) * fl * (1 + ta);
    cr = (P.a[0] * (1 - ta) + F.tint[0] * ta) * w;
    cg = (P.a[1] * (1 - ta) + F.tint[1] * ta) * w;
    cb = (P.a[2] * (1 - ta) + F.tint[2] * ta) * w;
  }
  if (RINGS && d2 < 5.76 * RR * RR) {
    // the rings: where this cell's ray crosses their plane
    const z = -(M[1] * qx + M[4] * qy) / M[7];
    const lx = M[0] * qx + M[3] * qy + M[6] * z, lz = M[2] * qx + M[5] * qy + M[8] * z;
    const rr = Math.hypot(lx, lz) / RR;
    if (rr > 1.24 && rr < 2.34 && !(z < 0 && d2 < 0.97 * RR * RR)) {
      const pf = (0.25 * smooth(1.26, 1.3, rr) + 0.75 * smooth(1.48, 1.52, rr) - 0.97 * smooth(1.93, 1.96, rr) + 0.57 * smooth(2.01, 2.04, rr) - 0.6 * smooth(2.27, 2.32, rr)) * (0.78 + 0.22 * Math.sin(rr * 60));
      const dl = qx * L[0] + qy * L[1] + z * L[2], off = d2 + z * z - dl * dl;
      const sh = dl < 0 ? 0.06 + 0.94 * smooth(0.9 * RR * RR, 1.06 * RR * RR, off) : 1; // the globe's shadow
      const lane = Math.floor(rr * GF * 0.6), an = Math.atan2(lz, lx) - ORBIT * ((lane + 0.5) / (GF * 0.6)) ** -1.5 * TR, fa = rr * GF * 0.45;
      const g1 = vn(fa * Math.cos(an) + 40, fa * Math.sin(an) + 40, 20 + lane), gr = 0.3 + 2.6 * g1 * g1;
      let w = RING * pf * sh * gr * fl;
      const q = smooth(1.28, 2.3, rr);
      let r0 = P.b[0] + (P.a[0] - P.b[0]) * q, g0 = P.b[1] + (P.a[1] - P.b[1]) * q, b0 = P.b[2] + (P.a[2] - P.b[2]) * q;
      for (let i = 0; i < F.n; i++) {
        const j = i * 4;
        const k = F.at[j + 2];
        if (k < 0.5 || k > 2.5) continue;
        if (k < 1.5) {
          const p = Math.exp(-(((rr - F.at[j + 3]) / 0.11) ** 2));
          r0 += (F.c[j] - r0) * p; g0 += (F.c[j + 1] - g0) * p; b0 += (F.c[j + 2] - b0) * p;
          w *= 1 + 1.6 * p;
        } else {
          // a waiting app's ringlet: one lane in its colour, lit whatever the rings are there
          const p = Math.exp(-(((rr - F.at[j + 3]) / 0.045) ** 2)) * Math.min(1, F.c[j + 3]);
          r0 += (F.c[j] - r0) * p; g0 += (F.c[j + 1] - g0) * p; b0 += (F.c[j + 2] - b0) * p;
          w += (1.25 * sh * gr * fl * F.c[j + 3] - w) * p;
        }
      }
      cr += r0 * w; cg += g0 * w; cb += b0 * w;
    }
  }
  for (let i = 0; i < F.n; i++) {
    const j = i * 4;
    if (F.at[j + 2] > 0.5) continue;
    const dx = x - F.at[j], dy = y - F.at[j + 1], m = 1.3 * F.c[j + 3] * Math.exp(-(dx * dx + dy * dy) / 0.00022) * (0.6 + 0.8 * hash(c, r, 13));
    cr += F.c[j] * m; cg += F.c[j + 1] * m; cb += F.c[j + 2] * m;
  }
  if (cr + cg + cb < 0.01 && hash(c, r, 900) < 0.004) {
    const s = (0.1 + 0.22 * hash(c, r, 901) ** 2) * (0.75 + 0.25 * Math.sin(T * 0.4 + hash(c, r, 902) * TAU)) * fl; // a star
    cr = s; cg = s; cb = s * 1.05;
  }
  o[0] = cr; o[1] = cg; o[2] = cb;
}

const v3 = (a) => `vec3(${a.map(f1).join(", ")})`;
const LIGHT_GLSL = `
uniform vec4 uGeo; // centre x, y, size, specks per globe radius
uniform vec3 uSpin; // cos, sin of the globe's turn; the rings' clock
uniform float uFlash;
uniform vec4 uTint;
uniform int uN;
uniform vec4 uAt[${MAX}], uC[${MAX}];
uniform vec3 uPa, uPb;
const float RR = ${f1(RR)};
const vec3 L = ${v3(L)};
const mat3 MT = mat3(${M.map(f1).join(", ")}); // columns = M's rows: MT * v is M's transpose times v
vec3 cellLight(vec2 P, vec2 pix, out vec2 dir) {
  dir = vec2(0.0);
  ivec2 cc = ivec2(gl_FragCoord.xy);
  float qx = (P.x - uGeo.x) / uGeo.z, qy = (uGeo.y - P.y) / uGeo.z, d2 = qx * qx + qy * qy, GF = uGeo.w;
  float fl = 1.0 + 0.8 * uFlash, ti = uTint.a;
  vec3 col = vec3(0.0);
  if (d2 < RR * RR) {
    vec3 n = vec3(qx / RR, qy / RR, sqrt(1.0 - d2 / (RR * RR)));
    float lit = max(0.0, dot(n, L));
    vec3 l = MT * n;
    float sx = l.x * uSpin.x + l.z * uSpin.y, sz = l.z * uSpin.x - l.x * uSpin.y;
    float bn = 0.5 * (vn(2.0 * sx + 7.0, 5.0 * l.y + 3.0, 3) + vn(2.0 * sz + 3.0, 5.0 * l.y + 9.0, 4));
    float lat = asin(clamp(l.y, -1.0, 1.0)), band = 0.5 + 0.5 * sin(lat * 9.0 + 3.2 * bn);
    float g1 = 0.5 * (vn(sx * GF + 31.0, l.y * GF, 5) + vn(sz * GF + 11.0, l.y * GF + 5.0, 6)), gr = 0.3 + 3.6 * g1 * g1;
    float f = ${LANTERN
      ? "(0.08 + 0.62 * pow(n.z, 1.6)) * (0.62 + 0.38 * band) + 0.26 * pow(1.0 - n.z, 4.0)"
      : CRESCENT
        ? "0.015 + 1.5 * pow(lit, 0.75) * (0.7 + 0.3 * band) + 0.3 * pow(1.0 - n.z, 5.0) * smoothstep(-0.5, 0.3, n.x * L.x + n.y * L.y)"
        : "0.045 + 0.12 * lit * (0.6 + 0.4 * band) + 1.9 * pow(1.0 - n.z, 3.2) * (0.42 + 0.58 * pow(lit, 0.6))"};
    float q = clamp(0.5 - 0.5 * n.y + 0.12 * (band - 0.5), 0.0, 1.0), ta = 0.25 * ti;
    col = mix(mix(uPa, uPb, q), uTint.rgb, ta) * (f * gr * fl * (1.0 + ta));
    for (int i = 0; i < ${MAX}; i++) {
      if (i >= uN) break;
      if (uAt[i].z < 2.5) continue;
      float s = (lat - uAt[i].w) / 0.08, p = exp(-s * s);
      col = col * (1.0 - 0.85 * p * min(1.0, uC[i].a)) + uC[i].rgb * (0.8 * p * uC[i].a * gr * fl * (0.45 + 0.55 * n.z));
    }
  } else if (d2 < 2.25 * RR * RR) {
    float d = sqrt(d2) / RR, lit = max(0.0, (qx * L.x + qy * L.y) / (d * RR));
    float ta = min(1.0, 1.6 * ti);
    float w = ${f1(AURA * 1.1)} * exp(-(d - 1.0) / 0.06) * (0.25 + 0.75 * pow(lit, 0.7)) * (0.4 + 1.2 * hash3(cc.x, cc.y, 12)) * fl * (1.0 + ta);
    col = mix(uPa, uTint.rgb, ta) * w;
  }
  ${RINGS ? `if (d2 < 5.76 * RR * RR) {
    float z = -(${f1(M[1])} * qx + ${f1(M[4])} * qy) / ${f1(M[7])};
    vec3 l = MT * vec3(qx, qy, z);
    float rr = length(l.xz) / RR;
    if (rr > 1.24 && rr < 2.34 && !(z < 0.0 && d2 < 0.97 * RR * RR)) {
      float pf = (0.25 * smoothstep(1.26, 1.3, rr) + 0.75 * smoothstep(1.48, 1.52, rr) - 0.97 * smoothstep(1.93, 1.96, rr) + 0.57 * smoothstep(2.01, 2.04, rr) - 0.6 * smoothstep(2.27, 2.32, rr)) * (0.78 + 0.22 * sin(rr * 60.0));
      float dl = qx * L.x + qy * L.y + z * L.z, off = d2 + z * z - dl * dl;
      float sh = dl < 0.0 ? 0.06 + 0.94 * smoothstep(0.9 * RR * RR, 1.06 * RR * RR, off) : 1.0;
      float lane = floor(rr * GF * 0.6), an = atan(l.z, l.x) - ${f1(ORBIT)} * pow((lane + 0.5) / (GF * 0.6), -1.5) * uSpin.z, fa = rr * GF * 0.45;
      float g1 = vn(fa * cos(an) + 40.0, fa * sin(an) + 40.0, 20 + int(lane)), gr = 0.3 + 2.6 * g1 * g1;
      float w = ${f1(RING)} * pf * sh * gr * fl;
      vec3 rc = mix(uPb, uPa, smoothstep(1.28, 2.3, rr));
      for (int i = 0; i < ${MAX}; i++) {
        if (i >= uN) break;
        float k = uAt[i].z;
        if (k < 0.5 || k > 2.5) continue;
        if (k < 1.5) {
          float s = (rr - uAt[i].w) / 0.11, p = exp(-s * s);
          rc = mix(rc, uC[i].rgb, p);
          w *= 1.0 + 1.6 * p;
        } else {
          float s = (rr - uAt[i].w) / 0.045, p = exp(-s * s) * min(1.0, uC[i].a);
          rc = mix(rc, uC[i].rgb, p);
          w += (1.25 * sh * gr * fl * uC[i].a - w) * p;
        }
      }
      col += rc * w;
    }
  }` : ""}
  for (int i = 0; i < ${MAX}; i++) {
    if (i >= uN) break;
    if (uAt[i].z > 0.5) continue;
    vec2 dd = P - uAt[i].xy;
    col += uC[i].rgb * (1.3 * uC[i].a * exp(-dot(dd, dd) / 0.00022) * (0.6 + 0.8 * hash3(cc.x, cc.y, 13)));
  }
  if (col.r + col.g + col.b < 0.01 && hash3(cc.x, cc.y, 900) < 0.004) {
    float h1 = hash3(cc.x, cc.y, 901), s = (0.1 + 0.22 * h1 * h1) * (0.75 + 0.25 * sin(uT * 0.4 + hash3(cc.x, cc.y, 902) * 6.2831853)) * fl;
    col = vec3(s, s, s * 1.05);
  }
  return col;
}`;

startSheen({
  label: "A glowing ringed planet made of specks of light, drawn in characters on black, its shadow falling across the rings.",
  debug: "planet",
  glsl: LIGHT_GLSL,
  light,
  frame,
  bind(gl, u) {
    gl.uniform4f(u.uGeo, CX, CY, BASE, GF);
    gl.uniform3f(u.uSpin, CS, SN, TR);
    gl.uniform1f(u.uFlash, F.flash);
    gl.uniform4fv(u.uTint, F.tint);
    gl.uniform1i(u.uN, F.n);
    gl.uniform4fv(u["uAt[0]"], F.at);
    gl.uniform4fv(u["uC[0]"], F.c);
    gl.uniform3fv(u.uPa, P.a);
    gl.uniform3fv(u.uPb, P.b);
  },
  look: { ramp: ".:-=+*#%@", wash: 0.4, wexp: 1.5, wpow: 1.0, lift: 0, t0: 0, gain: 0, base: 1, dice: 0.2 },
  state: () => ({ look: LOOK, lanterns: LANT, waiting: apps.waiting.map((w) => ({ source: w.source, at: moonXY(w.i).map((v) => +(v * H).toFixed(0)), in10s: moonXY(w.i, T + 10).map((v) => +(v * H).toFixed(0)) })), reactions: F.n }),
});
