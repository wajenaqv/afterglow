// Canopy, in 3D: standing on the forest floor, looking up towards the sun
// through the leaves. After ASCII Lab's "Bird in the Canopy" (the owner's
// reference; its method, our own code: that repo has no licence).
//
// The forest is real geometry, built once: trees on a jittered grid, each a
// trunk, limbs and twigs (tubes) ending in sprays of leaves (each leaf an
// instance of a small folded quad). An irregular slit is kept clear between
// the crowns where the sun shines through. Every frame the GPU:
//   1. draws the forest from the sun into a shadow map (the leaves sway, so
//      the shadows move),
//   2. draws it from the camera: bark lit where the sun reaches it, leaves
//      dark from below and glowing where the sun shines through them,
//   3. marches the mist along every view ray, lit where the shadow map says
//      the sun gets through: the shafts (forward scattering, so brightest
//      towards the sun),
//   4. turns the light into characters the reference's way: light averaged
//      into cells and exposed, a character whose measured ink matches
//      0.285 * brightness^0.83 (with a fixed per-cell dither), / and \ where
//      the brightness changes fast on a diagonal, and a tinted "paper" behind
//      every character (the picture is in the paper as much as the ink).
//
// GPU only: a million-odd triangles and a shadow map have no canvas 2D
// version. Without WebGL2 (or with ?render=cpu) canopy.html loads the flat
// canopy (canopy.js) instead, and a lost GPU context switches to it.
//
// Reactions: a message sends a bird across the sun (its shadow sweeps through
// the shafts) and the light takes the app's colour, fading over its
// afterglow; each waiting app colours one shaft of sunlight through the gap,
// breathing, and resting the cursor on the shaft for a moment marks it seen
// (it fades); a flash brightens the mist.
//
// Options: ?tint=natural|warm|cool|grey|green ?exposure ?fps ?seed ?debug

import { params, num, STILL, STILL_AT, HOVER, pointer, onReaction, sendStill, paceFrames, fontReady, wholePx, seeded } from "./common.js";
import { trackApps, now as realNow } from "./waiting.js";
import { watchSeen } from "./techy.js";
import { compile, QUAD_VS, buildAtlas, GLYPH_GLSL } from "./glyph-atlas.js";

const reduced = !STILL && matchMedia("(prefers-reduced-motion: reduce)").matches;
const preview = params.has("preview");
const clamp = (v, a = 0, b = 1) => (v < a ? a : v > b ? b : v);

// ---- palettes: a grade on the light (sun/mist tint, saturation) ----
const GRADES = {
  natural: { tint: [1, 1, 1], sat: 1 },
  warm: { tint: [1.18, 1.0, 0.72], sat: 0.95 },
  cool: { tint: [0.82, 0.95, 1.2], sat: 0.9 },
  grey: { tint: [1, 1, 1], sat: 0 },
  green: { tint: [0.55, 1.15, 0.78], sat: 0.7 },
};
const GRADE = GRADES[params.get("tint")] ?? GRADES.natural;
const EXPOSURE = num("exposure", 5, 0.5, 12);
const FOG = num("fog", 0.058, 0.002, 0.2); // the mist layer's density at its densest (per m, round 5 m up)
const CELL_ROWS = num("rows", 90, 40, 160); // character rows on the screen (the reference has ~80)

// ---- small vector maths ----
const add = (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const mul = (a, k) => [a[0] * k, a[1] * k, a[2] * k];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const norm = (v) => mul(v, 1 / Math.hypot(...v));
const v3 = (a) => `vec3(${a.map((x) => x.toFixed(5)).join(",")})`;

// ---- the view (metres, z up) ----
const EYE = [0, 0, 1.65];
const SUN = norm([-0.36, 0.3, 0.88]); // about 62 degrees up
// The camera, the reference's way: a wide lens (the frame is 2 x 0.89 tan units
// tall), aimed so the sun sits a little left of centre and above the middle,
// and rolled, so the trunks lean across the frame instead of standing up
const AP = 1.78; // the frame's height in tan units
const SUN_AT = [-0.08, 0.13]; // where the sun shows: screen heights from the middle, y up
const ROLL = (-19 * Math.PI) / 180;
const { F, RT, UP } = (() => {
  let F = SUN, RT, UP;
  for (let i = 0; i < 12; i++) {
    const r0 = norm(cross(F, [0, 0, 1])), u0 = cross(r0, F);
    RT = add(mul(r0, Math.cos(ROLL)), mul(u0, Math.sin(ROLL)));
    UP = sub(mul(u0, Math.cos(ROLL)), mul(r0, Math.sin(ROLL)));
    // the sun's direction is F + AP (x RT + y UP), scaled: solve for F
    F = norm(sub(SUN, mul(add(mul(RT, SUN_AT[0]), mul(UP, SUN_AT[1])), AP * dot(SUN, F))));
  }
  return { F, RT, UP };
})();
// a point on screen (x across, y up, in screen heights from the middle) at a depth along the view
const at = (x, y, d) => add(EYE, mul(add(F, mul(add(mul(RT, x), mul(UP, y)), AP)), d));
const SR = norm(cross(SUN, [0, 0, 1])), SU = cross(SR, SUN); // across the sun's direction
const SLIT = [0.1, -0.06]; // the gap's middle, on the plane at eye height along the sun
const SLIT_R = num("slit", 0.55, 0.2, 2); // the gap's radius (m) at eye height along the sun
const SHADOW_EXT = 24, SHADOW_DEP = 60, SHADOW_N = 1536;

// ---- the forest ----
const R = seeded(num("seed", 6, 0, 1e6) * 7919 + 1); // seed 6: trunks framing the gap (picked from a sheet of seeds)
const rr = (a, b) => a + (b - a) * R();
const gauss = () => (R() + R() + R() + R() - 2) * 0.87;
const BARK = [0.085, 0.066, 0.05];
const LEAF_COLOURS = [[0.09, 0.135, 0.035], [0.07, 0.115, 0.03], [0.11, 0.145, 0.04], [0.055, 0.095, 0.03], [0.12, 0.16, 0.045]];
const bark = []; // per vertex: position 3, normal 3, sway, shade
const leaves = []; // per leaf: centre 3, axis 3 (its length), side 3 (half width), colour 3

function tube(pts, r0, r1, sides, sway0, sway1) {
  const shade = rr(0.8, 1.15);
  let side = norm(cross(sub(pts[1], pts[0]), Math.abs(norm(sub(pts[1], pts[0]))[2]) > 0.9 ? [1, 0, 0] : [0, 0, 1]));
  const rings = [];
  for (let i = 0; i < pts.length; i++) {
    const t = i / (pts.length - 1);
    const d = norm(sub(pts[Math.min(i + 1, pts.length - 1)], pts[Math.max(i - 1, 0)]));
    side = norm(sub(side, mul(d, dot(side, d))));
    const up = cross(d, side), r = r0 + (r1 - r0) * t, ring = [];
    for (let k = 0; k < sides; k++) {
      const a = (k / sides) * Math.PI * 2, n = add(mul(side, Math.cos(a)), mul(up, Math.sin(a)));
      ring.push([add(pts[i], mul(n, r * rr(0.9, 1.1))), n]);
    }
    rings.push([ring, sway0 + (sway1 - sway0) * t]);
  }
  const put = ([p, n], sw, s) => bark.push(p[0], p[1], p[2], n[0], n[1], n[2], sw, s);
  for (let i = 0; i + 1 < rings.length; i++)
    for (let k = 0; k < sides; k++) {
      const [A, sa] = rings[i], [B, sb] = rings[i + 1], k2 = (k + 1) % sides, s = shade * rr(0.85, 1.1);
      put(A[k], sa, s); put(A[k2], sa, s); put(B[k], sb, s);
      put(A[k2], sa, s); put(B[k2], sb, s); put(B[k], sb, s);
    }
}
// The waiting apps' shafts: lines along the sun from points round the gap, a
// few metres out, each through its own small hole in the leaves. Parallel to
// the sun, they all show as rays fanning out from it. Plain sunlight until an
// app colours one.
const BEAM_W = 0.3; // half width (m)
const BEAM_FEET = [...Array(8)].map((_, i) => {
  const a = (i / 8) * Math.PI * 2 + 0.3, r = i % 2 ? 5.2 : 3.3;
  return [SLIT[0] + Math.cos(a) * r, SLIT[1] + Math.sin(a) * r, EYE[2]];
});
// leaves whose sun shadow at eye height falls in the slit, or in a shaft's hole, are left out
function inSlit(px, py, pz) {
  const k = (pz - EYE[2]) / SUN[2];
  if (k < 0) return false;
  const fx = px - SUN[0] * k, fy = py - SUN[1] * k;
  for (const b of BEAM_FEET) if (Math.hypot(fx - b[0], fy - b[1]) < 0.62) return true;
  const x = fx - SLIT[0], y = fy - SLIT[1];
  const a = Math.atan2(y, x), r = SLIT_R * (1 + 0.22 * Math.cos(3 * a + 0.5) + 0.1 * Math.sin(5 * a + 1.3));
  return Math.hypot(x * 0.85, y) < r * (1 + 0.012 * k);
}
// The opening on screen: a pool of light round the sun and a channel from it
// up and to the right between the crowns, lobed (screen heights, y up)
const OPEN_TO = [0.27, 0.52], OPEN_TAIL = [-0.24, -0.06];
function inOpening(cx, cy, cz) {
  const rx = cx - EYE[0], ry = cy - EYE[1], rz = cz - EYE[2];
  const z = rx * F[0] + ry * F[1] + rz * F[2];
  if (z < 1) return false;
  const x = (rx * RT[0] + ry * RT[1] + rz * RT[2]) / z / AP, y = (rx * UP[0] + ry * UP[1] + rz * UP[2]) / z / AP;
  const lobe = (t) => 1 + 0.35 * Math.sin(t * 19 + 1.3) * Math.sin(t * 7.3 + 0.4);
  const seg = (b, w0, w1) => {
    const vx = b[0] - SUN_AT[0], vy = b[1] - SUN_AT[1], t = Math.max(0, Math.min(1, ((x - SUN_AT[0]) * vx + (y - SUN_AT[1]) * vy) / (vx * vx + vy * vy)));
    return Math.hypot(x - SUN_AT[0] - vx * t, y - SUN_AT[1] - vy * t) < (w0 + (w1 - w0) * t) * lobe(t + b[0]);
  };
  return Math.hypot(x - SUN_AT[0], (y - SUN_AT[1]) * 1.15) < 0.04 * lobe(Math.atan2(y - SUN_AT[1], x - SUN_AT[0])) || seg(OPEN_TO, 0.03, 0.014) || seg(OPEN_TAIL, 0.02, 0.008);
}
// a spray of leaves along a twig (plain numbers: it runs ~100k times)
function spray(a, b, count, size) {
  const dx = b[0] - a[0], dy = b[1] - a[1], dz = b[2] - a[2];
  for (let i = 0; i < count; i++) {
    const t = Math.pow(R(), 0.7);
    const cx = a[0] + dx * t + gauss() * 0.32 * size, cy = a[1] + dy * t + gauss() * 0.32 * size, cz = a[2] + dz * t + gauss() * 0.18 * size;
    if (inSlit(cx, cy, cz) || inOpening(cx, cy, cz)) continue;
    const h = R() * Math.PI * 2;
    // axis, then a side across it, rolled about the axis
    let ax = Math.cos(h), ay = Math.sin(h), az = rr(-0.8, 0.55);
    const al = Math.hypot(ax, ay, az);
    ax /= al; ay /= al; az /= al;
    let sx = ay, sy = -ax; // axis x up, flattened
    const sl = Math.hypot(sx, sy) || 1;
    sx /= sl; sy /= sl;
    const nx = ay * 0 - az * sy, ny = az * sx - ax * 0, nz = ax * sy - ay * sx; // axis x side
    const roll = rr(-0.9, 0.9), c = Math.cos(roll), sn = Math.sin(roll);
    const qx = sx * c + nx * sn, qy = sy * c + ny * sn, qz = nz * sn;
    const len = size * Math.exp(gauss() * 0.28) * 0.36, wid = len * rr(0.2, 0.33);
    const col = LEAF_COLOURS[(R() * LEAF_COLOURS.length) | 0], k = rr(0.7, 1.25);
    leaves.push(cx, cy, cz, ax * len, ay * len, az * len, qx * wid, qy * wid, qz * wid, col[0] * k, col[1] * k, col[2] * k);
  }
}
function tree(x, y, h, r) {
  const lean = [rr(-0.5, 0.5), rr(-0.5, 0.5)], pts = [];
  for (let i = 0; i <= 8; i++) {
    const t = i / 8;
    pts.push([x + lean[0] * t + gauss() * 0.08 * t, y + lean[1] * t + gauss() * 0.08 * t, -0.3 + h * t]);
  }
  tube(pts, r, r * 0.18, 10, 0, 0.15);
  const nl = 7 + ((R() * 4) | 0), a0 = R() * 6.28;
  for (let l = 0; l < nl; l++) {
    const t = 0.3 + 0.65 * (l / nl) + rr(-0.03, 0.03);
    const j = pts[Math.min(8, Math.round(t * 8))];
    const ang = a0 + l * 2.4 + rr(-0.3, 0.3), reach = h * rr(0.24, 0.36) * (1.1 - 0.4 * t);
    const dir = norm([Math.cos(ang), Math.sin(ang), rr(0.25, 0.8)]);
    const elbow = add(add(j, mul(dir, reach * 0.5)), [gauss() * 0.2, gauss() * 0.2, gauss() * 0.15]);
    const end = add(add(j, mul(dir, reach)), [gauss() * 0.3, gauss() * 0.3, gauss() * 0.2]);
    tube([j, elbow, end], r * 0.32 * (1.2 - t), 0.02, 6, 0.1, 0.5);
    for (const o of [elbow, add(mul(elbow, 0.5), mul(end, 0.5)), end])
      for (let f = 0; f < 3; f++) {
        const fd = norm(add(mul(dir, 0.5), [gauss() * 0.6, gauss() * 0.6, rr(0.1, 0.6)]));
        const tip = add(o, mul(fd, rr(0.6, 1.4)));
        tube([o, tip], 0.03, 0.006, 3, 0.5, 0.8);
        spray(o, tip, 30 + ((R() * 20) | 0), rr(1.0, 1.45));
      }
  }
}
// A crown the reference's way: a stem up into it, then many twigs to points
// spread through an ellipsoid (wide across the view, shallower in depth),
// each ending in a spray of big leaves
function crown(c, r, tips = 22) {
  const base = add(c, [rr(-0.3, 0.3), rr(-0.3, 0.3), -r * 0.9]);
  tube([base, add(mul(base, 0.4), mul(c, 0.6)), c], 0.09, 0.015, 6, 0.2, 0.5);
  for (let k = 0; k < tips; k++) {
    let d = [gauss(), gauss(), gauss()];
    d = mul(norm(d), rr(0.4, 1));
    const tip = add(c, add(add(mul(RT, d[0] * r), mul(UP, d[1] * r * 0.85)), mul(F, d[2] * r * 0.6)));
    const foot = add(base, mul(sub(c, base), (k + 1) / (tips + 1)));
    const joint = add(add(foot, mul(sub(tip, foot), 0.56)), [gauss() * 0.11, gauss() * 0.11, gauss() * 0.11]);
    tube([foot, joint, tip], 0.025, 0.004, 3, 0.5, 0.8);
    const ax = norm(sub(tip, foot));
    spray(sub(tip, mul(ax, rr(0.2, 0.45))), add(tip, mul(ax, rr(0.1, 0.39))), 44 + ((R() * 16) | 0), 1.35);
  }
}
// a trunk from below the frame up into the canopy (screen places and depths)
function trunk(p0, p1, r) {
  const pts = [];
  for (let i = 0; i <= 6; i++) {
    const t = i / 6, q = at(p0[0] + (p1[0] - p0[0]) * t, p0[1] + (p1[1] - p0[1]) * t, (p0[2] + (p1[2] - p0[2]) * t) * NEAR);
    pts.push(add(q, [gauss() * 0.06 * t, gauss() * 0.06 * t, 0]));
  }
  tube(pts, r, r * 0.3, 12, 0, 0.12);
  return pts[6];
}
const BUILD_AT = performance.now();
const ASPECT = innerWidth / innerHeight, HALF = ASPECT / 2 + 0.1;
const NEAR = num("near", 0.6, 0.3, 1.5); // the composition's depths are scaled by this
// The composition (screen heights from the middle, y up; depth in metres).
// Made for a tall frame first, with more on the sides for a wide one.
// near trunks from below the frame, leaning in with the roll
const TRUNKS = [
  [[0.27, -0.62, 3.2], [0.17, 0.62, 7.5], 0.42],
  [[-0.27, -0.62, 5], [-0.2, 0.55, 11], 0.4],
  [[0.03, -0.62, 12], [0.0, 0.05, 19], 0.3],
  [[0.2, -0.62, 13], [0.16, 0.0, 17], 0.28],
  [[-0.6, -0.62, 4.5], [-0.5, 0.62, 10], 0.45],
  [[0.62, -0.62, 6], [0.5, 0.6, 12], 0.42],
  [[-0.83, -0.6, 9], [-0.75, 0.3, 15], 0.35],
  [[0.86, -0.6, 10], [0.8, 0.2, 16], 0.33],
];
const tops = [];
for (const [p0, p1, r] of TRUNKS) if (Math.abs(p0[0]) < HALF) tops.push(trunk(p0, p1, r));
// an overhead limb from the near right trunk across the top, crowns along it
const limb = [tops[0], at(0.08, 0.5, 8 * NEAR), at(-0.06, 0.52, 8.6 * NEAR), at(-0.16, 0.46, 9 * NEAR)];
tube(limb, 0.2, 0.05, 8, 0.1, 0.35);
// big crowns round the frame, leaving the opening (the leaves in it are dropped)
const CROWNS = [
  // close round the sun: their leaves cross the light
  [-0.02, 0.3, 7, 1.8], [0.12, 0.25, 7.5, 1.8], [-0.17, 0.18, 8, 1.8], [0.1, 0.0, 8.5, 1.8], [-0.1, -0.02, 8, 1.6],
  [-0.2, 0.38, 9, 2.4], [-0.24, 0.02, 10, 2.2], [0.22, 0.12, 9.5, 2.3], [0.18, -0.25, 12, 2.6], [-0.18, -0.33, 11, 2.4],
  [0.25, 0.48, 8, 2.0], [0.02, -0.2, 17, 3.0], [-0.05, 0.55, 12, 2.2], [0.0, -0.45, 14, 2.6], [0.06, 0.5, 8.4, 1.6], [-0.12, 0.48, 9, 1.7],
  [-0.5, 0.3, 9, 2.4], [-0.55, -0.1, 10, 2.5], [-0.48, -0.42, 11, 2.4], [0.52, 0.32, 9, 2.4], [0.55, -0.08, 10, 2.5], [0.5, -0.42, 12, 2.6],
  [-0.8, 0.25, 10, 2.4], [-0.78, -0.25, 11, 2.6], [0.8, 0.25, 10, 2.4], [0.8, -0.25, 11, 2.6],
];
for (const [x, y, d, r] of CROWNS) if (Math.abs(x) < HALF) crown(at(x, y, d * NEAR), r * (0.55 + 0.45 * NEAR));
// near sprays, close enough to glow green where the sun gets through
for (const [x, y, d] of [[0.24, -0.08, 3.2], [-0.2, -0.48, 3.5], [0.6, -0.3, 3.4], [-0.62, 0.1, 3.3]]) {
  if (Math.abs(x) > HALF) continue;
  const c = at(x, y, d);
  for (let k = 0; k < 4; k++) spray(add(c, [gauss() * 0.4, gauss() * 0.4, gauss() * 0.3]), add(c, [gauss() * 0.6, gauss() * 0.6, gauss() * 0.4]), 30, 0.9);
}
// and a grove further off, for depth
for (let gx = -4; gx <= 4; gx++)
  for (let gy = -4; gy <= 4; gy++) {
    const x = gx * 7 + rr(-2.5, 2.5), y = gy * 7 + rr(-2.5, 2.5);
    const ahead = x * F[0] + y * F[1];
    if (Math.hypot(x, y) < 14 || ahead < 0) continue;
    tree(x, y, rr(13, 19), rr(0.3, 0.45));
  }
const BARK_V = new Float32Array(bark), LEAF_I = new Float32Array(leaves);
const NBARK = BARK_V.length / 8, NLEAF = LEAF_I.length / 12;
bark.length = leaves.length = 0; // the typed copies are all that's needed
const BUILD_MS = performance.now() - BUILD_AT;

// ---- the bird: a flat glider, wings flapping ----
// per vertex: x (forward), y (right), z (up), how much the flap lifts it
const BIRD_V = new Float32Array([
  // body
  0.42, 0, 0, 0, -0.3, 0.05, 0, 0, -0.3, -0.05, 0, 0,
  // tail
  -0.25, 0, 0, 0, -0.48, 0.12, 0, 0, -0.48, -0.12, 0, 0,
  // wings: two triangles each, the tips lift with the flap
  0.14, 0, 0, 0, -0.08, 0, 0, 0, 0.02, 0.45, 0, 0.5,
  -0.08, 0, 0, 0, -0.06, 0.45, 0, 0.5, 0.02, 0.45, 0, 0.5,
  0.02, 0.45, 0, 0.5, -0.06, 0.45, 0, 0.5, -0.1, 0.78, 0, 1,
  0.14, 0, 0, 0, 0.02, -0.45, 0, 0.5, -0.08, 0, 0, 0,
  -0.08, 0, 0, 0, 0.02, -0.45, 0, 0.5, -0.06, -0.45, 0, 0.5,
  0.02, -0.45, 0, 0.5, -0.1, -0.78, 0, 1, -0.06, -0.45, 0, 0.5,
]);
const NBIRD = BIRD_V.length / 4;

const beamFoot = (i) => BEAM_FEET[i % 8];

// ---- shaders ----
const COMMON = `
const vec3 EYE = ${v3(EYE)}, SUN = ${v3(SUN)}, F = ${v3(F)}, RT = ${v3(RT)}, UP = ${v3(UP)}, SR = ${v3(SR)}, SU = ${v3(SU)};
const float AP = ${AP.toFixed(3)}, EXT = ${SHADOW_EXT.toFixed(1)}, DEP = ${SHADOW_DEP.toFixed(1)};
uniform float uT, uGust;
vec3 windAt(vec3 p, float sway) {
  return p + sway * uGust * vec3(sin(uT * 0.9 + p.x * 0.35 + p.z * 0.2) * 0.12 + sin(uT * 2.3 + p.y * 1.7) * 0.03,
                                 cos(uT * 0.7 + p.y * 0.35 + p.z * 0.15) * 0.1 + cos(uT * 2.1 + p.x * 1.9) * 0.03, 0.0);
}
vec3 lightSpace(vec3 p) { vec3 l = p - EYE; return vec3(dot(l, SR), dot(l, SU), dot(l, SUN)); }
uniform vec4 uBird;    // x, y, z, on
uniform vec4 uBirdDir; // forward x, y, z, flap
vec3 birdAt(vec4 v) {
  vec3 f = uBirdDir.xyz, r = normalize(cross(f, vec3(0.0, 0.0, 1.0))), u = cross(r, f);
  float s = 1.15;
  return uBird.xyz + (f * v.x + r * v.y + u * (v.z + v.w * uBirdDir.w)) * s;
}
// the camera: clip position of a world point (uAsp = screen width / height)
uniform float uAsp;
vec4 camClip(vec3 p) {
  vec3 r = p - EYE;
  float z = dot(r, F), n = 0.1, f = 90.0;
  return vec4(dot(r, RT) / (AP * 0.5 * uAsp), dot(r, UP) / (AP * 0.5), (z * (f + n) - 2.0 * f * n) / (f - n), z);
}
vec4 sunClip(vec3 p) { vec3 l = lightSpace(p); return vec4(l.x / EXT, l.y / EXT, -l.z / DEP, 1.0); }`;
// vertex shaders only (gl_VertexID)
const LEAF_GLSL = `
// one leaf: 4 triangles of a quad folded along the midrib
const vec3 LEAF_T[12] = vec3[12](
  vec3(-0.48, 0.0, 0.0), vec3(0.0, 1.0, 0.0), vec3(0.0, 0.0, 0.08),
  vec3(0.0, 0.0, 0.08), vec3(0.0, 1.0, 0.0), vec3(0.52, 0.0, -0.06),
  vec3(-0.48, 0.0, 0.0), vec3(0.0, 0.0, 0.08), vec3(0.0, -1.0, 0.0),
  vec3(0.0, 0.0, 0.08), vec3(0.52, 0.0, -0.06), vec3(0.0, -1.0, 0.0));
vec3 leafPos(vec3 c, vec3 ax, vec3 sd, out vec3 n) {
  vec3 t = LEAF_T[gl_VertexID];
  vec3 nn = normalize(cross(ax, sd));
  n = normalize(nn - normalize(sd) * sign(float(gl_VertexID < 6) - 0.5) * 0.25);
  return windAt(c + ax * t.x + sd * t.y + nn * t.z * length(ax), 0.9);
}`;

const SHADOW_BARK_VS = `#version 300 es
in vec3 aP; in vec3 aN; in float aSway;
${COMMON}
void main() { gl_Position = sunClip(windAt(aP, aSway)); }`;
const SHADOW_LEAF_VS = `#version 300 es
in vec3 aC; in vec3 aA; in vec3 aS;
${COMMON}
${LEAF_GLSL}
void main() { vec3 n; gl_Position = sunClip(leafPos(aC, aA, aS, n)); }`;
const SHADOW_BIRD_VS = `#version 300 es
in vec4 aB;
${COMMON}
void main() { gl_Position = uBird.w > 0.5 ? sunClip(birdAt(aB)) : vec4(2.0, 2.0, 2.0, 1.0); }`;
const DEPTH_FS = `#version 300 es
precision highp float; out vec4 o; void main() { o = vec4(0.0); }`;

const SUNVIS = `
uniform highp sampler2D uShadow;
float sunVis(vec3 p, bool soft) {
  vec3 l = lightSpace(p);
  vec2 uv = l.xy / EXT * 0.5 + 0.5;
  if (uv.x < 0.0 || uv.y < 0.0 || uv.x > 1.0 || uv.y > 1.0) return 1.0;
  float me = (-l.z / DEP) * 0.5 + 0.5;
  if (!soft) return me - 0.002 > texture(uShadow, uv).r ? 0.0 : 1.0;
  vec2 px = 1.0 / vec2(textureSize(uShadow, 0));
  float v = 0.0;
  for (int i = -1; i <= 1; i++) for (int j = -1; j <= 1; j++) v += me - 0.0015 > texture(uShadow, uv + vec2(i, j) * px).r ? 0.0 : 1.0;
  return v / 9.0;
}`;

// scene: colour, and distance in alpha
const SCENE_BARK_VS = `#version 300 es
in vec3 aP; in vec3 aN; in float aSway; in float aShade;
${COMMON}
out vec3 vP; out vec3 vN; out vec3 vC; out float vKind;
void main() { vP = windAt(aP, aSway); vN = aN; vC = ${v3(BARK)} * aShade; vKind = 0.0; gl_Position = camClip(vP); }`;
const SCENE_LEAF_VS = `#version 300 es
in vec3 aC; in vec3 aA; in vec3 aS; in vec3 aCol;
${COMMON}
${LEAF_GLSL}
out vec3 vP; out vec3 vN; out vec3 vC; out float vKind;
float h1(float n) { return fract(sin(n * 12.9898) * 43758.5453); }
void main() { vec3 n; vP = leafPos(aC, aA, aS, n); vN = n; vC = aCol; vKind = 1.08 + 0.16 * h1(float(gl_InstanceID)); gl_Position = camClip(vP); }`;
const SCENE_BIRD_VS = `#version 300 es
in vec4 aB;
${COMMON}
out vec3 vP; out vec3 vN; out vec3 vC; out float vKind;
void main() { vP = birdAt(aB); vN = vec3(0.0, 0.0, 1.0); vC = vec3(0.01); vKind = 3.0; gl_Position = uBird.w > 0.5 ? camClip(vP) : vec4(2.0, 2.0, 2.0, 1.0); }`;
const SCENE_FS = `#version 300 es
precision highp float;
${COMMON}
${SUNVIS}
uniform vec3 uBirdC; // the bird's rim (an app's colour, or the sun's)
in vec3 vP; in vec3 vN; in vec3 vC; in float vKind;
out vec4 o;
void main() {
  vec3 n = normalize(vN);
  if (dot(n, vP - EYE) > 0.0) n = -n;
  float facing = dot(n, SUN);
  vec3 c;
  if (vKind > 2.5) {
    // the bird: a dark shape with the sun catching its edge
    c = vC + uBirdC * 0.08;
  } else {
    float vis = sunVis(vP + (facing >= 0.0 ? n : -n) * 0.02, true);
    if (vKind < 0.5) c = vC * (0.16 + 0.1 * max(n.z, 0.0) + max(facing, 0.0) * vis * 0.9);
    else {
      float trans = vKind - 1.0;
      float refl = max(facing, 0.0) * vis * 0.92, thru = max(-facing, 0.0) * vis * trans * 1.45;
      c = vC * (0.13 + 0.12 * max(n.z, 0.0) + refl + thru) + vec3(vC.x * 0.65, vC.y * 0.31, vC.z * 0.08) * (thru + refl * 0.47);
    }
  }
  o = vec4(c, length(vP - EYE));
}`;

// mist: march each view ray, sun from the shadow map; then the sky, the sun, the glare
const MIST_FS = `#version 300 es
precision highp float;
${COMMON}
${SUNVIS}
uniform sampler2D uScene;
uniform vec2 uRes;
uniform float uFlash, uPulseA;
uniform vec3 uPulseC;
uniform vec4 uBeamP[8]; // foot x, y, z, strength (0: none)
uniform vec3 uBeamC[8];
out vec4 o;
float h(vec2 p) { return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }
float fogAt(vec3 p) {
  float level = (p.z - 4.8) / 5.5;
  float drift = 0.78 + 0.13 * sin(0.83 * p.x + 0.45 * p.z) + 0.09 * sin(0.72 * p.y - 0.37 * p.x);
  // the mist lives under the canopy
  return (${FOG.toFixed(4)} * exp(-0.5 * level * level) * drift + 0.005) * (1.0 - smoothstep(11.0, 15.0, p.z));
}
// sunlight fades on its way down through the mist
float fogToSun(vec3 p) { return exp(-0.023 * max(14.0 - p.z, 0.0) / SUN.z); }
void main() {
  vec4 sc = texelFetch(uScene, ivec2(gl_FragCoord.xy), 0);
  vec2 uv = vec2((gl_FragCoord.x / uRes.x - 0.5) * uAsp, gl_FragCoord.y / uRes.y - 0.5);
  vec3 rd = normalize(F + AP * (uv.x * RT + uv.y * UP));
  float mu = dot(rd, SUN);
  const float G = 0.7;
  float phase = (1.0 - G * G) / pow(1.0 + G * G - 2.0 * G * mu, 1.5);
  bool sky = sc.a <= 0.0;
  float tEnd = sky ? 45.0 : min(sc.a, 45.0);
  const int N = 40;
  float dt = tEnd / float(N), jit = h(gl_FragCoord.xy), T = 1.0;
  vec3 lightC = mix(vec3(0.14, 0.27, 0.30), uPulseC * 0.36, uPulseA * 0.7) * (1.0 + 1.5 * uFlash);
  vec3 fog = vec3(0.0);
  float direct = 0.0;
  for (int i = 0; i < N; i++) {
    vec3 p = EYE + rd * ((float(i) + jit) * dt);
    float dens = fogAt(p);
    float loss = 1.0 - exp(-dens * dt);
    float v = sunVis(p, false) * fogToSun(p);
    fog += T * loss * 0.74 * (vec3(0.010, 0.033, 0.042) + lightC * v * phase * 0.3);
    direct += T * loss * 0.74 * v * phase * 0.3;
    T *= 1.0 - loss;
  }
  // the waiting apps' shafts, worked out exactly (they're thinner than a mist step):
  // where the view ray passes the shaft's line, how much of the shaft it crosses,
  // and whether the sun reaches that point
  for (int k = 0; k < 8; k++) {
    if (uBeamP[k].w <= 0.0) continue;
    vec3 w0 = EYE - uBeamP[k].xyz;
    float b = dot(rd, SUN), d = dot(rd, w0), e = dot(SUN, w0), den = max(1e-4, 1.0 - b * b);
    float t = (b * e - d) / den, s = (e - b * d) / den;
    if (t <= 0.0 || t > tEnd || s < 0.0) continue;
    vec3 pr = EYE + rd * t;
    float dist = length(pr - (uBeamP[k].xyz + SUN * s)) / ${BEAM_W.toFixed(3)};
    if (dist > 3.0) continue;
    float dens = fogAt(pr);
    float path = 2.0 * ${BEAM_W.toFixed(3)} / sqrt(den);
    fog += uBeamC[k] * (uBeamP[k].w * exp(-dist * dist) * min(path, 3.0) * dens * phase * 6.0 * sunVis(pr, false) * exp(-0.045 * t));
  }
  vec3 surf = sky ? vec3(0.021, 0.05, 0.07) + vec3(2.1, 1.84, 1.42) * smoothstep(0.99994, 0.99997, mu) : sc.rgb;
  float off = 1.0 - mu;
  vec3 veil = mix(vec3(1.0, 0.94, 0.79), uPulseC, uPulseA * 0.5) * (0.03 * exp(-off / 0.03) + 0.5 * exp(-off / 0.0022)) * sunVis(EYE + SUN * 0.5, false);
  o = vec4(surf * T + fog + veil, direct);
}`;

// cells: average each cell's 2 x 4 samples, grade and expose, then the
// reference's last touches, all driven by the direct light the mist scattered
// (in its units, after our exposure): shadows a little deeper where little
// light falls, the shafts lifted, and the paper behind the characters pushed
// to white where the light is strongest (so the glare reads as light, not as
// a block of heavy characters). Out: ink (rgb, a = luminance) and paper.
const CELL_FS = `#version 300 es
precision highp float;
uniform sampler2D uLight;
uniform ivec2 uGrid; // cols, rows
uniform vec3 uTint;
uniform float uSat, uExpo;
layout(location = 0) out vec4 oInk;
layout(location = 1) out vec4 oPaper;
const vec3 LUMA = vec3(0.2126, 0.7152, 0.0722);
float sm(float x) { x = clamp(x, 0.0, 1.0); return x * x * (3.0 - 2.0 * x); }
void main() {
  ivec2 c = ivec2(gl_FragCoord.xy); // y = the row from the top
  ivec2 sz = textureSize(uLight, 0);
  vec4 s = vec4(0.0);
  for (int y = 0; y < 4; y++) for (int x = 0; x < 2; x++) s += texelFetch(uLight, ivec2(c.x * 2 + x, sz.y - 1 - (c.y * 4 + y)), 0);
  s /= 8.0;
  vec3 lin = mix(vec3(dot(s.rgb, LUMA)), s.rgb, uSat) * uTint * uExpo;
  float direct = s.a * uExpo, luma = dot(lin, LUMA);
  lin *= 0.84 + 0.16 * sm((direct - 0.2) / 0.55) + 0.39 * sm((direct - 0.47) / 1.38) * (1.0 - sm((luma - 0.71) / 0.71));
  vec3 rgb = 255.0 * pow(clamp(1.0 - exp(-2.6 * max(lin, 0.0)), 0.0, 1.0), vec3(0.75));
  float light = dot(lin, LUMA);
  vec3 paper = vec3(2.0, 4.0, 5.0) + 0.43 * rgb, ink = min(vec3(255.0), rgb * 1.18 + 11.0);
  paper += 0.18 * sm((direct - 0.65) / 1.05) * (1.0 - sm((light - 0.66) / 0.4)) * (ink - paper);
  float hl = 0.94 * sm((light - 1.04) / 1.1) * sm((direct - 1.22) / 2.12);
  vec3 white = vec3(252.0, 255.0, 253.0);
  paper += hl * (white - paper);
  ink += 0.4 * hl * (white - ink);
  oInk = vec4(ink / 255.0, dot(rgb, LUMA) / 255.0);
  oPaper = vec4(paper / 255.0, 1.0);
}`;

// characters: the reference's way (see the top)
const RAMP = " .,:;-=+*ivtcoxzXJ$B#@%";
const GLYPHS = RAMP + "/\\";
const NG = RAMP.length;
const GLYPH_FS = `#version 300 es
precision highp float;
precision highp int;
uniform sampler2D uCells, uPaper;
uniform ivec2 uGrid;
uniform vec2 uCell;  // device px per cell
uniform float uH;    // device px tall
uniform float uDens[${NG}];
uniform float uPlain;
${GLYPH_GLSL}
out vec4 o;
float hash3(int x, int y, int z) {
  uint h = uint(x) * 374761393u + uint(y) * 668265263u + uint(z) * 2147483647u;
  h = (h ^ (h >> 13u)) * 1274126177u;
  h = h ^ (h >> 16u);
  return (float(h) + 0.5) / 4294967296.0;
}
float lumAt(ivec2 c) { return texelFetch(uCells, clamp(c, ivec2(0), uGrid - 1), 0).a; }
void main() {
  vec2 p = vec2(gl_FragCoord.x, uH - gl_FragCoord.y);
  ivec2 c = ivec2(floor(p / uCell));
  if (c.x >= uGrid.x || c.y >= uGrid.y) { o = vec4(0.0, 0.0, 0.0, 1.0); return; }
  vec4 cell = texelFetch(uCells, c, 0);
  vec3 rgb = cell.rgb * 255.0;
  float l = cell.a;
  // ink matched to brightness, with a fixed dither per cell
  float target = 0.285 * pow(l, 0.83) + (hash3(c.x, c.y, 991) * 2.0 - 1.0) * 0.008;
  float best = 1e9; int g = 0;
  for (int k = 0; k < ${NG}; k++) {
    float gum = -log(-log(hash3(c.x, c.y, k)));
    float e = abs(uDens[k] - target) - 0.0038 * gum;
    if (e < best) { best = e; g = k; }
  }
  // strokes where the brightness changes fast on a diagonal
  float dx = (lumAt(c + ivec2(1, 0)) - lumAt(c - ivec2(1, 0))) * 0.5;
  float dy = (lumAt(c + ivec2(0, 1)) - lumAt(c - ivec2(0, 1))) * 0.5;
  if (length(vec2(dx, dy)) > 0.12 && l > 0.13 && abs(dx) < 2.0 * abs(dy) && abs(dy) < 2.0 * abs(dx)) g = dx * dy > 0.0 ? ${NG} : ${NG + 1};
  vec3 paper = texelFetch(uPaper, c, 0).rgb * 255.0;
  vec3 ink = rgb;
  float cov = g == 0 ? 0.0 : glyphInk(float(g), ink, p - vec2(c) * uCell);
  if (uPlain > 0.5) { o = vec4(cell.rgb, 1.0); return; } // ?plain: the light without characters
  o = vec4(mix(paper, ink, cov) / 255.0, 1.0);
}`;

// ---- the renderer ----
function makeRenderer(canvas) {
  const gl = canvas.getContext("webgl2", { alpha: false, antialias: false, depth: false, stencil: false, preserveDrawingBuffer: STILL });
  if (!gl) return null;
  const floatTargets = gl.getExtension("EXT_color_buffer_float") || gl.getExtension("EXT_color_buffer_half_float");
  if (!floatTargets) return null;

  const prog = (vs, fs) => {
    const p = compile(gl, vs, fs);
    p.u = new Proxy(p.u, { get: (o, k) => (k in o ? o[k] : null) });
    return p;
  };
  const P = {
    sBark: prog(SHADOW_BARK_VS, DEPTH_FS),
    sLeaf: prog(SHADOW_LEAF_VS, DEPTH_FS),
    sBird: prog(SHADOW_BIRD_VS, DEPTH_FS),
    bark: prog(SCENE_BARK_VS, SCENE_FS),
    leaf: prog(SCENE_LEAF_VS, SCENE_FS),
    bird: prog(SCENE_BIRD_VS, SCENE_FS),
    mist: prog(QUAD_VS, MIST_FS),
    cell: prog(QUAD_VS, CELL_FS),
    glyph: prog(QUAD_VS, GLYPH_FS),
  };
  const buf = (data) => {
    const b = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, b);
    gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
    return b;
  };
  const barkBuf = buf(BARK_V), leafBuf = buf(LEAF_I), birdBuf = buf(BIRD_V);
  // a vertex array for a program: [name, buffer, size, stride floats, offset floats, per instance]
  const vao = (prog, attrs) => {
    const a = gl.createVertexArray();
    gl.bindVertexArray(a);
    for (const [name, b, size, stride, off, inst] of attrs) {
      const loc = gl.getAttribLocation(prog.p, name);
      if (loc < 0) continue;
      gl.bindBuffer(gl.ARRAY_BUFFER, b);
      gl.enableVertexAttribArray(loc);
      gl.vertexAttribPointer(loc, size, gl.FLOAT, false, stride * 4, off * 4);
      if (inst) gl.vertexAttribDivisor(loc, 1);
    }
    return a;
  };
  const BARK_A = [["aP", barkBuf, 3, 8, 0], ["aN", barkBuf, 3, 8, 3], ["aSway", barkBuf, 1, 8, 6], ["aShade", barkBuf, 1, 8, 7]];
  const LEAF_A = [["aC", leafBuf, 3, 12, 0, 1], ["aA", leafBuf, 3, 12, 3, 1], ["aS", leafBuf, 3, 12, 6, 1], ["aCol", leafBuf, 3, 12, 9, 1]];
  const BIRD_A = [["aB", birdBuf, 4, 4, 0]];
  const V = {
    sBark: vao(P.sBark, BARK_A), sLeaf: vao(P.sLeaf, LEAF_A), sBird: vao(P.sBird, BIRD_A),
    bark: vao(P.bark, BARK_A), leaf: vao(P.leaf, LEAF_A), bird: vao(P.bird, BIRD_A),
    quad: gl.createVertexArray(),
  };

  const tex = (w, h, internal, format, type) => {
    const t = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texImage2D(gl.TEXTURE_2D, 0, internal, w, h, 0, format, type, null);
    for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.NEAREST], [gl.TEXTURE_MAG_FILTER, gl.NEAREST], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
    return t;
  };
  const fbo = (color, depth) => {
    const f = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, f);
    if (color) gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, color, 0);
    if (depth) gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, depth, 0);
    gl.drawBuffers([color ? gl.COLOR_ATTACHMENT0 : gl.NONE]);
    return f;
  };
  const shadowDepth = tex(SHADOW_N, SHADOW_N, gl.DEPTH_COMPONENT24, gl.DEPTH_COMPONENT, gl.UNSIGNED_INT);
  const shadowFb = fbo(null, shadowDepth);
  const atlas = gl.createTexture();
  let L = null; // per layout: targets and sizes

  return {
    layout({ W, H, dpr, cw, ch, cols, rows, fontPx, font, dens }) {
      if (L) for (const t of [L.scene, L.sceneDepth, L.light, L.cells, L.paper]) gl.deleteTexture(t);
      const sw = cols * 2, sh = rows * 4;
      canvas.width = Math.round(W * dpr);
      canvas.height = Math.round(H * dpr);
      const scene = tex(sw, sh, gl.RGBA16F, gl.RGBA, gl.HALF_FLOAT), sceneDepth = tex(sw, sh, gl.DEPTH_COMPONENT24, gl.DEPTH_COMPONENT, gl.UNSIGNED_INT);
      const light = tex(sw, sh, gl.RGBA16F, gl.RGBA, gl.HALF_FLOAT), cells = tex(cols, rows, gl.RGBA16F, gl.RGBA, gl.HALF_FLOAT), paper = tex(cols, rows, gl.RGBA16F, gl.RGBA, gl.HALF_FLOAT);
      const cellFb = fbo(cells, null);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT1, gl.TEXTURE_2D, paper, 0);
      gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
      const slots = buildAtlas(gl, atlas, GLYPHS, { cw, ch, dpr, fontPx, font });
      L = { sw, sh, cols, rows, asp: (cols * cw) / (rows * ch), scene, sceneDepth, light, cells, paper, sceneFb: fbo(scene, sceneDepth), lightFb: fbo(light, null), cellFb, slots, cellPx: [cw * dpr, ch * dpr], dens };
    },
    draw(f) {
      if (!L) return;
      const common = (p) => {
        gl.useProgram(p.p);
        gl.uniform1f(p.u.uT, f.t);
        gl.uniform1f(p.u.uGust, f.gust);
        gl.uniform1f(p.u.uAsp, L.asp);
        gl.uniform4f(p.u.uBird, f.bird[0], f.bird[1], f.bird[2], f.birdOn ? 1 : 0);
        gl.uniform4f(p.u.uBirdDir, f.birdDir[0], f.birdDir[1], f.birdDir[2], f.flap);
      };
      const shadowTex = (p, unit) => {
        gl.activeTexture(gl.TEXTURE0 + unit);
        gl.bindTexture(gl.TEXTURE_2D, shadowDepth);
        gl.uniform1i(p.u.uShadow, unit);
      };
      gl.enable(gl.DEPTH_TEST);
      gl.depthFunc(gl.LESS);
      // 1. from the sun
      gl.bindFramebuffer(gl.FRAMEBUFFER, shadowFb);
      gl.viewport(0, 0, SHADOW_N, SHADOW_N);
      gl.clear(gl.DEPTH_BUFFER_BIT);
      common(P.sBark); gl.bindVertexArray(V.sBark); gl.drawArrays(gl.TRIANGLES, 0, NBARK);
      common(P.sLeaf); gl.bindVertexArray(V.sLeaf); gl.drawArraysInstanced(gl.TRIANGLES, 0, 12, NLEAF);
      if (f.birdOn) { common(P.sBird); gl.bindVertexArray(V.sBird); gl.drawArrays(gl.TRIANGLES, 0, NBIRD); }
      // 2. from the camera
      gl.bindFramebuffer(gl.FRAMEBUFFER, L.sceneFb);
      gl.viewport(0, 0, L.sw, L.sh);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      for (const [p, v, n, inst] of [[P.bark, V.bark, NBARK, 0], [P.leaf, V.leaf, 12, NLEAF], [P.bird, V.bird, NBIRD, 0]]) {
        if (p === P.bird && !f.birdOn) continue;
        common(p);
        shadowTex(p, 0);
        gl.uniform3fv(p.u.uBirdC, f.birdC);
        gl.bindVertexArray(v);
        if (inst) gl.drawArraysInstanced(gl.TRIANGLES, 0, n, inst);
        else gl.drawArrays(gl.TRIANGLES, 0, n);
      }
      gl.disable(gl.DEPTH_TEST);
      gl.bindVertexArray(V.quad);
      // 3. mist
      gl.bindFramebuffer(gl.FRAMEBUFFER, L.lightFb);
      common(P.mist);
      shadowTex(P.mist, 0);
      gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, L.scene); gl.uniform1i(P.mist.u.uScene, 1);
      gl.uniform2f(P.mist.u.uRes, L.sw, L.sh);
      gl.uniform1f(P.mist.u.uFlash, f.flash);
      gl.uniform1f(P.mist.u.uPulseA, f.pulseA);
      gl.uniform3fv(P.mist.u.uPulseC, f.pulseC);
      gl.uniform4fv(P.mist.u["uBeamP[0]"], f.beamP);
      gl.uniform3fv(P.mist.u["uBeamC[0]"], f.beamC);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      // 4a. cells
      gl.bindFramebuffer(gl.FRAMEBUFFER, L.cellFb);
      gl.viewport(0, 0, L.cols, L.rows);
      gl.useProgram(P.cell.p);
      gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, L.light); gl.uniform1i(P.cell.u.uLight, 0);
      gl.uniform2i(P.cell.u.uGrid, L.cols, L.rows);
      gl.uniform3fv(P.cell.u.uTint, GRADE.tint);
      gl.uniform1f(P.cell.u.uSat, GRADE.sat);
      gl.uniform1f(P.cell.u.uExpo, EXPOSURE);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      // 4b. characters, to the screen
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.useProgram(P.glyph.p);
      gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, L.cells); gl.uniform1i(P.glyph.u.uCells, 0);
      gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, atlas); gl.uniform1i(P.glyph.u.uAtlas, 1);
      gl.activeTexture(gl.TEXTURE2); gl.bindTexture(gl.TEXTURE_2D, L.paper); gl.uniform1i(P.glyph.u.uPaper, 2);
      gl.uniform1f(P.glyph.u.uAtlasW, L.slots.slotW);
      gl.uniform1f(P.glyph.u.uAtlasH, L.slots.slotH);
      gl.uniform2i(P.glyph.u.uGrid, L.cols, L.rows);
      gl.uniform2f(P.glyph.u.uCell, L.cellPx[0], L.cellPx[1]);
      gl.uniform1f(P.glyph.u.uH, canvas.height);
      gl.uniform1fv(P.glyph.u["uDens[0]"], L.dens);
      gl.uniform1f(P.glyph.u.uPlain, params.has("plain") ? 1 : 0);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
  };
}

// ---- per-frame state ----
const apps = trackApps({ onSeen: (a) => fading.push({ i: a.i, colour: a.colour, t0: realNow() }) });
const fading = [];
let pulse = null;
const BIRD = { t0: -1e9, dur: 7, colour: null, side: 1 };
let nextBird = realNow() + 12 + Math.random() * 10;
function launchBird(colour = null) {
  BIRD.t0 = realNow();
  BIRD.colour = colour;
  BIRD.side = Math.random() < 0.5 ? 1 : -1;
  nextBird = realNow() + BIRD.dur + 25 + Math.random() * 30;
}
onReaction((r) => {
  if (r.type !== "pulse" || !Array.isArray(r.colour)) return;
  const colour = r.colour.map((v) => v / 255);
  if (!reduced && !STILL) launchBird(colour);
  pulse = { colour, tc: realNow() + (reduced || STILL ? 0 : BIRD.dur * 0.5), tau: Math.max(2, r.afterglow ?? 6) };
});
const frame = { t: 0, gust: 0.6, bird: [0, 0, 0], birdDir: [1, 0, 0], birdOn: false, flap: 0, birdC: [1, 0.94, 0.8], flash: 0, pulseA: 0, pulseC: [1, 1, 1], beamP: new Float32Array(32), beamC: new Float32Array(24) };
const start = performance.now();
function step(nowMs) {
  const rn = realNow();
  const t = STILL ? STILL_AT : reduced ? 40 : (nowMs - start) / 1000 + 40;
  frame.t = t % 2400;
  frame.gust = reduced ? 0.3 : 0.5 + 0.35 * Math.sin(t * 0.13) * Math.sin(t * 0.071 + 1);
  // the bird: glides across the sun under the canopy, about 5.5 m up the sun's line, flapping as it comes and goes
  if (!reduced && !STILL && rn > nextBird && rn - BIRD.t0 > BIRD.dur) launchBird();
  const u = (rn - BIRD.t0) / BIRD.dur;
  frame.birdOn = u >= 0 && u <= 1;
  if (frame.birdOn) {
    const s = (u - 0.5) * 2 * BIRD.side;
    const across = add(mul(SR, 1), mul(SU, 0.35));
    frame.bird = add(add(EYE, mul(SUN, 5.5)), add(mul(across, s * 6), [0, 0, -0.5 * s * s]));
    frame.birdDir = norm(mul(across, BIRD.side));
    const flap = clamp(1 - Math.abs(u - 0.5) * 2.4 + 0.5) < 0.6 ? 1 : 0;
    frame.flap = flap * 0.35 * Math.sin(rn * 14) + 0.05;
    frame.birdC = BIRD.colour ?? [1, 0.94, 0.8];
  }
  // reactions
  frame.flash = apps.flash();
  frame.pulseA = 0;
  if (pulse) {
    const d = rn - pulse.tc;
    if (d > pulse.tau * 3) pulse = null;
    else {
      frame.pulseA = d < 0 ? Math.exp(-((d / 1.4) ** 2)) : Math.exp(-d / (pulse.tau * 0.5));
      frame.pulseC = pulse.colour;
    }
  }
  apps.tidy();
  frame.beamP.fill(0);
  frame.beamC.fill(0);
  const beams = apps.waiting.map((a) => ({ i: a.i, k: apps.lit(a), colour: a.colour }));
  for (let k = fading.length - 1; k >= 0; k--) {
    const s = rn - fading[k].t0;
    if (s > 1.5) fading.splice(k, 1);
    else beams.push({ i: fading[k].i, k: 1 - s / 1.5, colour: fading[k].colour });
  }
  beams.slice(0, 8).forEach((b, k) => {
    const foot = beamFoot(b.i);
    frame.beamP.set([foot[0], foot[1], foot[2], Math.max(1e-4, b.k)], k * 4);
    frame.beamC.set(b.colour, k * 3);
  });
  if (HOVER && dims) watchSeen(apps.waiting, (a) => hoverPoint(a.i), dims.H, 0.01);
  return frame;
}

// Is the cursor on a waiting app's shaft? The ray under the cursor passes
// within the shaft's width of its line (in 3D: near the camera the shaft is
// wide on screen, far off thin). Returns the cursor's own point when it is,
// for watchSeen.
function hoverPoint(i) {
  if (!pointer.on || !dims) return [-9, -9];
  const X = pointer.x / dims.H, Y = pointer.y / dims.H;
  const rd = norm(add(F, mul(add(mul(RT, X - dims.A * 0.5), mul(UP, 0.5 - Y)), AP)));
  const foot = beamFoot(i), w0 = sub(EYE, foot);
  const bb = dot(rd, SUN), d = dot(rd, w0), e = dot(SUN, w0), den = Math.max(1e-4, 1 - bb * bb);
  const t = (bb * e - d) / den, s = (e - bb * d) / den;
  if (t <= 0 || s < 0) return [-9, -9];
  const gap = Math.hypot(...sub(add(EYE, mul(rd, t)), add(foot, mul(SUN, s))));
  return gap < BEAM_W * 1.6 ? [X, Y] : [-9, -9];
}

// ---- start ----
let dims = null;
export async function startForest() {
  const canvas = document.createElement("canvas");
  canvas.className = "canvas-wall";
  canvas.setAttribute("role", "img");
  canvas.setAttribute("aria-label", "Looking up from a forest floor at the sun through the leaves: shafts of light in the mist, drawn in glowing characters.");
  document.body.appendChild(canvas);
  let R_ = null;
  try {
    R_ = makeRenderer(canvas);
  } catch (e) {
    console.warn("canopy: the 3D renderer failed", e);
  }
  if (!R_) {
    canvas.remove();
    return false;
  }
  document.documentElement.dataset.renderer = "gpu";
  canvas.addEventListener("webglcontextlost", (e) => {
    e.preventDefault();
    canvas.remove();
    import("./canopy.js"); // the flat canopy, on the CPU
  });
  await fontReady();
  const relayout = () => {
    const dpr = STILL ? 1 : devicePixelRatio || 1;
    const W = innerWidth, H = innerHeight;
    const fontPx = Math.max(6, Math.min(16, H / (CELL_ROWS * 1.2)));
    const font = `400 ${fontPx}px "JetBrains Mono", ui-monospace, Menlo, Consolas, monospace`;
    const m = document.createElement("canvas").getContext("2d");
    m.font = font;
    const cw = wholePx(m.measureText("M").width, dpr), ch = wholePx(fontPx * 1.2, dpr);
    const cols = Math.ceil(W / cw), rows = Math.ceil(H / ch);
    // each character's ink: its mean coverage of a cell
    const mc = document.createElement("canvas");
    mc.width = Math.round(cw * dpr);
    mc.height = Math.round(ch * dpr);
    const g = mc.getContext("2d", { willReadFrequently: true });
    g.font = font.replace(/[\d.]+px/, `${fontPx * dpr}px`);
    g.textBaseline = "top";
    const dens = new Float32Array([...RAMP].map((c) => {
      g.clearRect(0, 0, mc.width, mc.height);
      g.fillStyle = "#fff";
      g.fillText(c, 0, 0);
      const d = g.getImageData(0, 0, mc.width, mc.height).data;
      let s = 0;
      for (let i = 3; i < d.length; i += 4) s += d[i];
      return s / (255 * mc.width * mc.height);
    }));
    dims = { W, H, A: W / H, cols, rows };
    R_.layout({ W, H, dpr, cw, ch, cols, rows, fontPx, font, dens });
  };
  relayout();
  let frameMs = 0;
  const render = (nowMs) => {
    const s = performance.now();
    R_.draw(step(nowMs));
    frameMs = frameMs * 0.9 + (performance.now() - s) * 0.1;
  };
  if (params.has("debug")) {
    window.__frameMs = () => frameMs;
    // where waiting app i's shaft can be rested on: a sample of CSS px points
    window.__shaft = (i) => {
      const keep = { ...pointer }, hits = [];
      pointer.on = true;
      for (let y = 0; y < innerHeight; y += 24) for (let x = 0; x < innerWidth; x += 24) {
        pointer.x = x; pointer.y = y;
        if (hoverPoint(i)[0] > -9) hits.push([x, y]);
      }
      Object.assign(pointer, keep);
      return hits.length ? { n: hits.length, mid: hits[hits.length >> 1], first: hits[0], last: hits[hits.length - 1] } : null;
    };
    window.__step = () => step(performance.now()); // run one frame's state by hand (a hidden tab gets no animation frames)
    window.__hover = () => ({ pointer: { ...pointer }, HOVER, at: apps.waiting.map((a) => [a.source, a.i, hoverPoint(a.i)]) });
    window.__forest = () => ({ buildMs: BUILD_MS, reduced, birdOn: frame.birdOn, bird: frame.bird, birdT0: BIRD.t0, now: realNow(), leaves: NLEAF, barkTris: NBARK / 3, dims, waiting: apps.waiting.map((a) => ({ source: a.source, at: hoverPoint(a.i) })) });
  }
  if (params.has("demo"))
    apps.waiting = [[0.15, 0.85, 0.35], [0.95, 0.3, 0.55], [0.4, 0.55, 1]].map((colour, i) => ({ source: "demo" + i, colour, i, born: realNow() - 5 }));
  if (STILL) {
    render(0);
    sendStill(canvas);
  } else {
    addEventListener("resize", () => {
      relayout();
      render(performance.now());
    });
    paceFrames(reduced ? 1 : preview ? 8 : num("fps", 20, 10, 30), render);
  }
  return true;
}
