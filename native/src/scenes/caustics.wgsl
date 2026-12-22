// Caustics: sunlight on the floor of a pool, gathered into a slow net of bright lines by the
// waves above it. The light is worked out in caustics_net.wgsl; here it is averaged down to
// one value a cell and coloured. Fine ripples make it
// shimmer, clouds pass over the sun and a breeze crosses now and then.
// p0: the breeze (where its patch is, which way it blows, how strong);
// p1: the light on the floor where it is thin; p2: on the lines; p3: at their brightest.
// at: where, how far out a message's ripple is (0: a waiting app), how much it bends the
//     light; c: its colour, how strong.
// breeze() (sheen/caustics.rs BREEZE) is put in front of this file.

@group(0) @binding(7) var fine: texture_2d<f32>;
@group(0) @binding(8) var net: texture_2d<f32>;

// the light averaged over each cell's 4 x 4 texels
@fragment
fn fs_net(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let c = vec2i(pos.xy) * 4;
  var s = vec4f(0.0);
  for (var j = 0; j < 4; j++) {
    for (var i = 0; i < 4; i++) {
      s += textureLoad(fine, c + vec2i(i, j), 0);
    }
  }
  return s / 16.0;
}

fn netAt(c: vec2i) -> vec4f {
  return textureLoad(net, clamp(c, vec2i(0), vec2i(textureDimensions(net)) - 1), 0);
}
fn lum(c: vec2i) -> f32 {
  return sqrt(dot(netAt(c).rgb, vec3f(0.3333)));
}
// how much sun gets past the clouds: two soft layers drifting over each other
fn cloud(P: vec2f) -> f32 {
  let x = P.x + 0.13 * sin(2.1 * P.y + 0.02 * u.t);
  let n = 0.62 * vnq(1.5 * x - 0.036 * u.t + 40.0, 1.7 * P.y + 0.011 * u.t + 40.0, 51)
    + 0.38 * vnq(2.9 * x - 0.022 * u.t + 40.0, 3.1 * P.y - 0.027 * u.t + 90.0, 52);
  return mix(0.118, 1.27, smoothstep(0.36, 0.62, n));
}

fn cellLight(P: vec2f, pix: vec2f, c: vec2i) -> Cell {
  // the way the lines run: across the way the light changes most, over the cells round this one
  var xx = 0.0;
  var yy = 0.0;
  var xy = 0.0;
  for (var j = -1; j <= 1; j++) {
    for (var i = -1; i <= 1; i++) {
      let q = c + vec2i(i, j);
      let g = vec2f(lum(q + vec2i(1, 0)) - lum(q - vec2i(1, 0)), lum(q + vec2i(0, 1)) - lum(q - vec2i(0, 1))) / pix;
      xx += g.x * g.x;
      yy += g.y * g.y;
      xy += g.x * g.y;
    }
  }
  var dir = vec2f(0.0, 1.0);
  if (xx + yy > 1e-6) {
    let a = 0.5 * atan2(2.0 * xy, xx - yy) + 1.5707963;
    dir = vec2f(cos(a), sin(a));
  }
  let here = netAt(c);
  let m = dot(here.rgb, vec3f(0.3333));
  let line = smoothstep(0.7, 2.6, m);
  let hot = smoothstep(2.6, 7.0, m);
  let deep = u.p[1].rgb;
  let lit = u.p[2].rgb;
  var o = deep * 0.3 * m + lit * (0.09 * max(m - 0.55, 0.0) + 0.62 * line * (0.5 + 0.16 * min(m, 5.0))) + u.p[3].rgb * 0.75 * hot;
  // the faint net underneath
  o += lit * 0.085 * smoothstep(0.7, 4.0, here.a) + deep * 0.08 * min(here.a, 2.0);
  // the lines' faint coloured edges
  o *= mix(vec3f(1.0), clamp(here.rgb / max(m, 0.05), vec3f(0.5), vec3f(1.6)), 0.55);
  // the crossings glint, each in its own time
  let glint = smoothstep(0.62, 0.9, vnq(9.0 * P.x + 0.5 * u.t, 9.0 * P.y - 0.7 * u.t, 61));
  o += (u.p[3].rgb * 0.55 * hot + lit * 0.12 * line) * glint;
  o *= cloud(P) * (1.0 + 0.45 * breeze(P - u.p[0].xy, u.p[0]));
  // reactions
  var tint = 0.0;
  var all = 1e-5;
  var app = vec3f(0.0);
  let n = i32(u.n);
  for (var i = 0; i < n; i++) {
    let d = distance(P, u.at[i].xy);
    let ring = u.at[i].z;
    let q = (d - ring) / (0.06 + 0.2 * ring);
    let w = u.c[i].a * select(1.3 * exp(-d * d / 0.014), exp(-q * q), ring > 0.0);
    app += u.c[i].rgb * w * w;
    all += w * w;
    tint = max(tint, min(w, 1.0));
  }
  app /= all;
  o = mix(o, app * (0.1 * m + 0.95 * line + 0.05) + vec3f(0.12 * hot), 0.95 * tint) * (1.0 + 0.5 * tint);
  // the pool of light, dying away towards the edges
  let aspect = u.res.x / u.res.y;
  let tall = aspect < 1.0;
  let v = (P - vec2f(select(0.6, 0.5, tall) * aspect + 0.04 * sin(u.t * 0.05), 0.54)) / vec2f(select(0.56, 0.8, tall) * aspect, 0.74);
  let lamp = exp(-1.25 * pow(dot(v, v), 1.3));
  return Cell(o * max(lamp, 0.6 * tint) * (1.0 + 0.8 * u.flash), dir);
}

// ---- the look: characters only where there is light, thinning out into specks at its edges ----
const WASH = 0.5;
const WEXP = 1.7;
const WPOW = 1.15;
const LIFT = 0.25;
const T0 = 0.07;
const GAIN = 2.6;
const BASE = 0.0;
const WHITE = 0.25;
const DICE = 0.3;
const JSCALE = 0.36363636;
const EQ = 0;
const BY_TONE = false;
const NR = 6.0;
const SPECKS = 0.5;
const DITHER = true;
