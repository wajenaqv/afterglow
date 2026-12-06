// Ink (src/wallpapers/ink.js). Before this file come the options' constants
// from sheen.rs: LIGHT (a star inside lights the ink), VEIL (a far veil behind).
// p0: the plume's centre x (screen heights) and scale; p1..p6: violet, magenta, teal,
// gold, the light's colour, the veil's colour.
// at: x, y, kind (0 a stain, 1 a drop), the drop's age; c: rgb, strength
const NS = 0.42; // the noise's swing
const INK_GAIN = 1.6;
const LP = vec2f(-0.15, -0.08); // the light inside, in the plume's own coordinates
const CEIL = 0.9; // the light's soft ceiling on the ink's brightness

fn fbm(x0: f32, y0: f32, s: i32) -> f32 {
  var x = x0;
  var y = y0;
  var a = 0.5;
  var v = 0.0;
  for (var i = 0; i < 4; i++) {
    v += a * (vnq(x, y, s + i) * 2.0 - 1.0);
    x = x * 2.03 + 1.7;
    y = y * 2.03 + 9.2;
    a *= 0.5;
  }
  return v * NS;
}

fn ink(P0: vec2f) -> vec3f {
  let t = u.t * 0.025;
  let P = (P0 - vec2f(u.p[0].x, 0.5)) * u.p[0].y;
  let q = 2.0 * vec2f(fbm(P.x + t * 0.6, P.y + t * 0.4, 1), fbm(P.x + 5.2 - t * 0.5, P.y + 1.3 + t * 0.3, 5));
  let r = 2.0 * vec2f(fbm(P.x + 2.2 * q.x + 1.7 + t * 0.8, P.y + 2.2 * q.y + 9.2, 9), fbm(P.x + 2.2 * q.x + 8.3, P.y + 2.2 * q.y + 2.8 - t * 0.7, 13));
  let f = 2.0 * fbm(P.x + 2.2 * r.x + t * 0.3, P.y + 2.2 * r.y, 17);
  let ang = atan2(P.y, P.x);
  let plume = length(vec2f(P.x * 0.8, P.y * 1.15) + 0.25 * r) - (0.42 + 0.12 * sin(ang * 3.0 + t * 4.0 + r.x * 2.0));
  let mask = 1.0 - smoothstep(-0.25, 0.12, plume);
  let ql = length(q);
  let rl = length(r);
  let dens = smoothstep(0.0, 0.9, f + 0.5 * ql - 0.1) * mask;
  let fil = pow(max(0.0, 1.0 - abs(2.0 * fbm(P.x * 1.8 + 1.6 * r.x + t, P.y * 1.8 + 1.6 * r.y, 21)) * 3.0), 14.0) * (1.0 - smoothstep(-0.1, 0.2, plume));
  let edge = exp(-pow(plume / 0.06, 2.0)) * smoothstep(0.2, 0.8, rl);
  let dust = smoothstep(-0.35, 0.1, 2.0 * fbm(P.x * 3.0 + 1.5 * r.x, P.y * 3.0 + 1.5 * r.y, 25));
  var col = mix(u.p[1].rgb, u.p[2].rgb, smoothstep(0.0, 0.6, f * 1.6 + 0.25));
  col = mix(col, u.p[3].rgb, smoothstep(0.25, 0.9, ql) * 0.75);
  col = mix(col, u.p[4].rgb, smoothstep(0.3, 0.75, abs(r.x)) * 0.55);
  let eg = mix(u.p[3].rgb, u.p[4].rgb, 0.5 + 0.5 * r.y);
  var o = (col * pow(dens, 2.4) * 1.5 + mix(col, vec3f(1.0), 0.5) * fil * 1.1 + eg * edge * 0.8) * (0.25 + 0.75 * dust) * (1.0 + 1.2 * u.flash) * INK_GAIN;
  if (LIGHT) {
    let l = P - LP;
    let d2 = dot(l, l);
    let b = 1.0 + 1.6 * exp(-d2 / 0.05);
    let wh = 0.3 * exp(-d2 / 0.02);
    let Y = (o.r + o.g + o.b) / 3.0;
    let Yb = Y * b;
    var cap = 1.0;
    if (Y > 1e-4) {
      cap = CEIL * (1.0 - exp(-Yb / CEIL)) / Yb;
    }
    let star = 1.4 * exp(-d2 / 0.00015) + 0.25 * exp(-d2 / 0.002) + 0.06 * exp(-d2 / 0.02);
    o = mix(o, vec3f(Y * 1.4), wh) * b * cap + u.p[5].rgb * star;
  }
  let n = i32(u.n);
  for (var i = 0; i < n; i++) {
    let e = P0 + 0.09 * r / u.p[0].y - u.at[i].xy;
    let d2 = dot(e, e);
    var dye: f32;
    if (u.at[i].z < 0.5) {
      dye = exp(-d2 / 0.0016) * u.c[i].a;
    } else {
      let age = u.at[i].w;
      let rad = 0.03 + 0.13 * smoothstep(0.0, 4.0, age);
      dye = exp(-d2 / (rad * rad)) * u.c[i].a * smoothstep(0.0, 0.5, age);
    }
    o += (u.c[i].rgb * (0.3 + 1.6 * dens + 1.2 * fil) - o) * min(1.0, dye) * 0.85;
  }
  return o;
}

fn cellLight(P: vec2f, pix: vec2f, cc: vec2i) -> Cell {
  var o = ink(P);
  // the far veil: faint, large, cooler, drifting slower than the plume; stars behind it dimmed
  var v = 0.0;
  if (VEIL) {
    v = smoothstep(-0.04, 0.22, fbm(P.x * 0.55 - u.t * 0.002 + 4.1, P.y * 0.55 + 0.3, 41)) * smoothstep(0.05, 0.45, P.x / (u.res.x / u.res.y) + 0.15);
    o += u.p[6].rgb * 0.75 * v;
  }
  // stars as planet draws them: only in the dark, mostly faint, each twinkling slowly
  if (o.r + o.g + o.b < 0.01 + 0.9 * v && hash3(cc.x, cc.y, 900) < 0.004) {
    let h1 = hash3(cc.x, cc.y, 901);
    let st = (0.1 + 0.22 * h1 * h1) * (0.75 + 0.25 * sin(u.t * 0.4 + hash3(cc.x, cc.y, 902) * TAU)) * (1.0 + u.flash) * (1.0 - 0.75 * v);
    o += vec3f(st, st, st * 1.05);
  }
  return Cell(o, vec2f(0.0));
}

// ---- the look: characters by brightness (ink.js `look`) ----
const WASH = 0.4;
const WEXP = 1.5;
const WPOW = 1.0;
const LIFT = 0.0;
const T0 = 0.0;
const GAIN = 0.0;
const BASE = 1.2;
const WHITE = 0.6;
const DICE = 0.2;
const JSCALE = 1.0;
const EQ = 1;
const BY_TONE = true;
const NR = 9.0;
