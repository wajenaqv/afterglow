// Caustics, the light itself: a fine mesh of sunlight, pushed sideways by the slope of the
// waves on its way down, lands on the pool's floor as bright as it has been squeezed. Where
// the sheet folds over itself the layers add up: the bright lines and their cusps.
//   fs_bend  -> how far each corner of the mesh is pushed (one texel a corner): the net's
//               waves in xy, the waves of the faint net underneath in zw
//   mesh     -> the mesh where it lands, added up, four texels a character cell each way:
//               red, green and blue bent slightly differently, the faint net in alpha
// breeze() (sheen/caustics.rs BREEZE) is put in front of this file.

const WAVES = 14;
const RIPPLES = 5;
struct Water {
  first: vec2f, // the mesh's first corner, screen heights
  step: vec2f, // from one corner to the next
  corners: vec2f, // how many, across and down
  floor: vec2f, // the floor drawn, screen heights
  texel: vec2f, // one texel of it, screen heights
  n: f32, // reactions in at
  t: f32,
  gust: vec4f,
  at: array<vec4f, 8>, // as in caustics.wgsl
  wave: array<vec4f, 38>, // wavenumber (x, y), push, phase: the net's, the faint net's, the breeze's ripples, the shimmer's
};
@group(0) @binding(0) var<uniform> w: Water;
@group(0) @binding(1) var bend: texture_2d<f32>;

fn push(i: i32, s: vec2f) -> vec2f {
  let v = w.wave[i];
  return normalize(v.xy) * v.z * cos(dot(v.xy, s) + v.w);
}

@fragment
fn fs_bend(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let s = w.first + floor(pos.xy) * w.step;
  var d = vec2f(0.0);
  var under = vec2f(0.0);
  for (var i = 0; i < WAVES; i++) {
    d += push(i, s);
    under += push(WAVES + i, s);
  }
  // the water is livelier in some places than others, and that wanders
  let lively = 0.85 + 0.3 * sin(1.9 * s.x + 0.031 * w.t) * sin(2.3 * s.y - 0.023 * w.t + 1.0);
  d *= lively;
  under *= lively;
  // the shimmer: fine ripples from every side, stronger here than there
  let here = 0.7 + 0.5 * sin(3.1 * s.x - 0.21 * w.t) * sin(3.7 * s.y + 0.17 * w.t);
  for (var i = 0; i < RIPPLES; i++) {
    d += here * push(2 * WAVES + RIPPLES + i, s);
  }
  // the breeze: fine ripples running with it, and the big waves a little steeper
  let g = breeze(s - w.gust.xy, w.gust);
  d *= 1.0 + 0.2 * g;
  for (var i = 0; i < RIPPLES; i++) {
    d += g * push(2 * WAVES + i, s);
  }
  let n = i32(w.n);
  for (var i = 0; i < n; i++) {
    let a = w.at[i];
    let e = s - a.xy;
    let r = length(e) + 1e-4;
    if (a.z > 0.0) { // a message: a drop's ripple
      let q = (r - a.z) / 0.07;
      let k = e / r * a.w * 0.03 * exp(-q * q) * sin(48.0 * (r - a.z));
      d += k;
      under += k;
    } else { // a waiting app: the waves calmed and the light gathered, so its knot stays wherever the net drifts
      let k = a.w * 0.8 * exp(-r * r / 0.02);
      d = d * (1.0 - k) - e * k;
      under = under * (1.0 - k) - e * k;
    }
  }
  return vec4f(d, under);
}

struct Corner {
  @builtin(position) pos: vec4f,
  @location(0) source: vec2f, // where on the water this light came from
  @location(1) @interpolate(flat) into: vec4f, // which colour it is
};
// one strip of the mesh is one instance: every row, once for each colour
@vertex
fn vs_mesh(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> Corner {
  let strips = u32(w.corners.y) - 1u;
  let colour = ii / strips;
  let c = vec2u(vi >> 1u, ii % strips + (vi & 1u));
  let s = w.first + vec2f(c) * w.step;
  let d = textureLoad(bend, vec2i(c), 0);
  var into = array<vec4f, 4>(vec4f(1.0, 0.0, 0.0, 0.0), vec4f(0.0, 1.0, 0.0, 0.0), vec4f(0.0, 0.0, 1.0, 0.0), vec4f(0.0, 0.0, 0.0, 1.0));
  // how far each falls
  var fall = array<f32, 4>(0.965, 1.0, 1.035, 1.25);
  let p = s + select(d.xy, d.zw, colour == 3u) * fall[colour];
  var out: Corner;
  out.pos = vec4f(p.x / w.floor.x * 2.0 - 1.0, 1.0 - p.y / w.floor.y * 2.0, 0.0, 1.0);
  out.source = s;
  out.into = into[colour];
  return out;
}
// how much of the water's light lands here (1: as much as with no waves)
@fragment
fn fs_mesh(v: Corner) -> @location(0) vec4f {
  let a = dpdx(v.source);
  let b = dpdy(v.source);
  return v.into * min(abs(a.x * b.y - a.y * b.x) / (w.texel.x * w.texel.y), 24.0);
}
