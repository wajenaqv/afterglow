// Black hole, trails and sweep views (blackholetrails.rs): every orbit is one
// instance of a fixed ring of line segments; this shader places them through
// the lens table and fades each streak. Plus the small passes round it: stars,
// the dark, the glow's blur, and the reactions drawn on top.

struct U {
  // x[0] = the picture's width and height (CSS px), the hole's centre
  // x[1] = sin and cos of the elevation, cos and sin of the roll
  // x[2] = px per M, spin, gain, pass (0 behind the hole, 1 in front)
  // x[3] = blur direction x y, the glow's strength, the screen's scale
  x: array<vec4f, 4>,
}
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var lensTable: texture_2d<f32>;
@group(1) @binding(0) var pic: texture_2d<f32>;
@group(1) @binding(1) var smooth_: sampler;

const R_MIN = 4.5;
const NR = 160.0;
const NPHI = 400.0;
const KS = 49.7434; // (NR - 1) / ln(R_MAX / R_MIN)
const DPHI = 0.015747332; // TAU / (NPHI - 1)
const SPIRAL = 0.035;
const SEGS = 320.0;

struct Lit {
  @builtin(position) pos: vec4f,
  @location(0) col: vec3f,
}

fn clip(p: vec2f) -> vec4f {
  return vec4f(p.x / u.x[0].x * 2.0 - 1.0, 1.0 - p.y / u.x[0].y * 2.0, 0.0, 1.0);
}

// b (impact parameter) for a point at radius r seen at angle phi round the hole; -1: nowhere
fn lens(r: f32, phi: f32) -> f32 {
  var f = vec2f(clamp(phi / DPHI, 0.0, NPHI - 1.001), clamp(log(r / R_MIN) * KS, 0.0, NR - 1.001));
  let i = vec2i(floor(f));
  f -= vec2f(i);
  let a = textureLoad(lensTable, i, 0).r;
  let b = textureLoad(lensTable, i + vec2i(1, 0), 0).r;
  let c = textureLoad(lensTable, i + vec2i(0, 1), 0).r;
  let d = textureLoad(lensTable, i + vec2i(1, 1), 0).r;
  if (min(min(a, b), min(c, d)) < 0.0) { return -1.0; }
  return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}
// screen x, y, then behind the hole (1) or in front (0), -1 for nowhere
fn proj(r: f32, a: f32) -> vec3f {
  let ca = cos(a);
  let sa = sin(a);
  let dir = vec2f(ca, sa * u.x[1].x);
  let depth = sa * u.x[1].y;
  let g = acos(clamp(-depth, -1.0, 1.0));
  let b = lens(r, g);
  if (b < 0.0) { return vec3f(0.0, 0.0, -1.0); }
  let i = dir / max(length(dir), 1e-6) * b;
  let s = u.x[0].zw + vec2f(i.x * u.x[1].z - i.y * u.x[1].w, -(i.x * u.x[1].w + i.y * u.x[1].z)) * u.x[2].x;
  return vec3f(s, select(0.0, 1.0, depth > 0.0));
}
// how far behind a streak's head (T: start angle, length, brightness) the angle a is, or -1
fn behindHead(T: vec3f, omega: f32, a: f32) -> f32 {
  if (T.z <= 0.0) { return -1.0; }
  let v = T.x + u.x[2].y * omega - a;
  let d = v - TAU * floor(v / TAU);
  return select(d, -1.0, d > T.y);
}
fn light(T: vec3f, d: f32) -> f32 {
  // max: at a streak's tail d / T.y can round to just over 1, and pow of a
  // negative is NaN, which Metal showed as bright white dashes
  return T.z * pow(max(1.0 - d / T.y, 0.0), 1.8);
}
// a vertex at angle a, d behind the head of streak T: where it is and its light
fn point(T: vec3f, r: f32, a: f32, d0: f32) -> vec4f {
  let on = select(0.0, 1.0, d0 >= 0.0 && d0 <= T.y);
  let d = clamp(d0, 0.0, T.y);
  let p = proj(r * (1.0 + SPIRAL * d), a);
  return vec4f(p, on * light(T, d) * (1.0 - 0.35 * cos(a) * u.x[1].y));
}

// orbit: r, omega, brightness; t1, t2: its streaks (brightness 0: none)
@vertex
fn vs_streak(@builtin(vertex_index) vi: u32, @location(0) orbit: vec4f, @location(1) col: vec3f, @location(2) t1: vec3f, @location(3) t2: vec3f) -> Lit {
  var o: Lit;
  o.pos = vec4f(2.0, 2.0, 0.0, 1.0); // nothing to draw: off the screen
  o.col = vec3f(0.0);
  let seg = vi / 2u;
  let a0 = f32(seg) / SEGS * TAU;
  let a1 = f32(seg + 1u) / SEGS * TAU;
  // both ends from one streak (the one over the segment's start, else its
  // end): ends from two overlapping streaks kinked from one radius to the other
  var d1 = behindHead(t1, orbit.y, a0);
  var d2 = behindHead(t2, orbit.y, a0);
  if (d1 < 0.0 && d2 < 0.0) {
    d1 = behindHead(t1, orbit.y, a1);
    d2 = behindHead(t2, orbit.y, a1);
    if (d1 >= 0.0) { d1 += a1 - a0; }
    if (d2 >= 0.0) { d2 += a1 - a0; }
  }
  let first = d1 >= 0.0 && (d2 < 0.0 || light(t1, clamp(d1, 0.0, t1.y)) >= light(t2, clamp(d2, 0.0, t2.y)));
  let T = select(t2, t1, first);
  let d = select(d2, d1, first);
  if (d < 0.0) { return o; }
  let p0 = point(T, orbit.x, a0, d);
  let p1 = point(T, orbit.x, a1, d - (a1 - a0));
  let side = select(1.0, 0.0, p0.z > 0.5 && p1.z > 0.5);
  if (p0.z < 0.0 || p1.z < 0.0 || side != u.x[2].w || p0.w + p1.w < 0.004) { return o; }
  let p = select(p0, p1, vi % 2u == 1u);
  o.pos = clip(p.xy);
  o.col = col * p.w * orbit.z * u.x[2].z;
  return o;
}

// a star: a small square (x, y, size in CSS px) in its colour
@vertex
fn vs_star(@builtin(vertex_index) vi: u32, @location(0) star: vec3f, @location(1) col: vec3f) -> Lit {
  var o: Lit;
  let corner = vec2f(f32(vi & 1u), f32(vi >> 1u));
  o.pos = clip(star.xy + corner * star.z);
  o.col = col;
  return o;
}

// the dark: triangles in CSS px
@vertex
fn vs_dark(@location(0) p: vec2f) -> Lit {
  var o: Lit;
  o.pos = clip(p);
  o.col = vec3f(0.0);
  return o;
}

@fragment
fn fs_lit(i: Lit) -> @location(0) vec4f {
  return vec4f(i.col, 1.0);
}

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return vec4f(select(-1.0, 3.0, i == 1u), select(-1.0, 3.0, i == 2u), 0.0, 1.0);
}
// a gaussian blur along x[3].xy (sigma 2 texels), same size in and out
@fragment
fn fs_blur(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let px = 1.0 / vec2f(textureDimensions(pic));
  let uv = at.xy * px;
  let w = array<f32, 5>(1.0, 0.8825, 0.6065, 0.3247, 0.1353);
  var s = textureSampleLevel(pic, smooth_, uv, 0.0).rgb;
  for (var i = 1; i < 5; i++) {
    let off = u.x[3].xy * px * f32(i);
    s += w[i] * (textureSampleLevel(pic, smooth_, uv + off, 0.0).rgb + textureSampleLevel(pic, smooth_, uv - off, 0.0).rgb);
  }
  return vec4f(s / 4.898, 1.0);
}
// the picture stretched over what is being drawn into, times x[3].z
@fragment
fn fs_copy(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let uv = at.xy / (u.x[0].xy * u.x[3].w);
  return vec4f(textureSampleLevel(pic, smooth_, uv, 0.0).rgb * u.x[3].z, 1.0);
}

// ---- the reactions, drawn over the picture ----
struct Over {
  @builtin(position) pos: vec4f,
  @location(0) local: vec4f, // along, across (CSS px), length (or radius), half width
  @location(1) col: vec4f,
  @location(2) kind: f32,
}
@vertex
fn vs_over(@location(0) p: vec2f, @location(1) local: vec4f, @location(2) col: vec4f, @location(3) kind: f32) -> Over {
  var o: Over;
  o.pos = clip(p);
  o.local = local;
  o.col = col;
  o.kind = kind;
  return o;
}
// what comes out is colour times alpha and alpha (alpha 0: the light is added)
@fragment
fn fs_over(i: Over) -> @location(0) vec4f {
  let dpr = u.x[3].w;
  if (i.kind < 0.5) {
    // a stroke with round ends
    let d = length(vec2f(i.local.x - clamp(i.local.x, 0.0, i.local.z), i.local.y));
    let a = i.col.a * clamp((i.local.w - d) * dpr + 0.5, 0.0, 1.0);
    return vec4f(i.col.rgb * a, a);
  }
  if (i.kind < 2.5) {
    // a clump: near white at the centre, its colour, then fading out
    let v = length(i.local.xy) / i.local.z;
    let c = i.col.rgb;
    var q = vec4f(0.0);
    if (v < 0.25) {
      q = vec4f(mix(mix(c, vec3f(1.0), 0.5), c, v / 0.25), 1.0);
    } else if (v < 0.6) {
      q = vec4f(mix(c, c * 0.4, (v - 0.25) / 0.35), 1.0);
    } else if (v < 1.0) {
      let k = 1.0 - (v - 0.6) / 0.4;
      q = vec4f(c * 0.4 * k, k);
    }
    return q * i.col.a;
  }
  // a ribbon of added light
  let a = i.col.a * clamp((i.local.w - abs(i.local.y)) * dpr + 0.5, 0.0, 1.0);
  return vec4f(i.col.rgb * a, 0.0);
}
