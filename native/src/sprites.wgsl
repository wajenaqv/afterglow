// Characters drawn anywhere on the picture, not only on the grid
// (scenes/sprites.rs), and plain coloured triangles. Both are laid over what
// is there: what comes out is colour times alpha, and alpha.

struct SU {
  res: vec2f, // the picture, CSS px
  dpr: f32,
  pad: f32,
  atlas: vec2f, // px per glyph slot in the atlas
  ink: vec2f,
}
@group(0) @binding(0) var<uniform> su: SU;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var smooth_: sampler;

fn clipOf(p: vec2f) -> vec4f {
  return vec4f(p.x / su.res.x * 2.0 - 1.0, 1.0 - p.y / su.res.y * 2.0, 0.0, 1.0);
}

struct Sprite {
  @builtin(position) pos: vec4f,
  @location(0) uv: vec2f,
  @location(1) col: vec4f,
}
// at: where the glyph's slot starts (CSS px), then its slot in the atlas
@vertex
fn vs_sprite(@builtin(vertex_index) vi: u32, @location(0) at: vec4f, @location(1) col: vec4f) -> Sprite {
  var o: Sprite;
  let corner = vec2f(f32(vi & 1u), f32(vi >> 1u));
  o.pos = clipOf(at.xy + corner * su.atlas / su.dpr);
  o.uv = (vec2f(at.z * su.atlas.x, 0.0) + corner * su.atlas) / vec2f(textureDimensions(atlas));
  o.col = col;
  return o;
}
@fragment
fn fs_sprite(i: Sprite) -> @location(0) vec4f {
  let a = i.col.a * glyphCover(textureSampleLevel(atlas, smooth_, i.uv, 0.0).r, i.col.rgb, su.ink);
  return vec4f(i.col.rgb * a, a);
}

struct Flat {
  @builtin(position) pos: vec4f,
  @location(0) col: vec4f,
}
// col: already colour times alpha, and alpha
@vertex
fn vs_flat(@location(0) p: vec2f, @location(1) col: vec4f) -> Flat {
  var o: Flat;
  o.pos = clipOf(p);
  o.col = col;
  return o;
}
@fragment
fn fs_flat(i: Flat) -> @location(0) vec4f {
  return i.col;
}

// ---- a soft glow under characters (a canvas's shadowBlur, a page's text-shadow) ----
struct GU {
  dir: vec2f,
  sigma: f32, // in the glow picture's own pixels
  strength: f32,
}
@group(1) @binding(0) var<uniform> gu: GU;
@group(1) @binding(1) var gpic: texture_2d<f32>;
@group(1) @binding(2) var gsmooth: sampler;

// a character drawn into the small glow picture: each small pixel takes the
// average ink over all the atlas pixels it covers (as a canvas blurs the
// whole-size text), not the one under its middle, which a thin stroke like
// "-" can fall between
@fragment
fn fs_gsource(i: Sprite) -> @location(0) vec4f {
  let size = vec2f(textureDimensions(atlas));
  let step = vec2f(dpdx(i.uv).x, dpdy(i.uv).y);
  let n = clamp(i32(ceil(max(abs(step.x) * size.x, abs(step.y) * size.y))), 1, 16);
  // stay inside this character's slot
  let slot = floor(i.uv.x * size.x / su.atlas.x);
  let lo = vec2f((slot * su.atlas.x + 0.5) / size.x, 0.5 / size.y);
  let hi = vec2f(((slot + 1.0) * su.atlas.x - 0.5) / size.x, 1.0 - 0.5 / size.y);
  var a = 0.0;
  for (var y = 0; y < n; y++) {
    for (var x = 0; x < n; x++) {
      let uv = clamp(i.uv + step * ((vec2f(f32(x), f32(y)) + 0.5) / f32(n) - 0.5), lo, hi);
      a += glyphCover(textureSampleLevel(atlas, smooth_, uv, 0.0).r, i.col.rgb, su.ink);
    }
  }
  a = i.col.a * a / f32(n * n);
  return vec4f(i.col.rgb * a, a);
}

@fragment
fn fs_gblur(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let px = 1.0 / vec2f(textureDimensions(gpic));
  let uv = at.xy * px;
  var s = textureSampleLevel(gpic, gsmooth, uv, 0.0);
  var total = 1.0;
  for (var i = 1; i <= 8; i++) {
    let w = exp(-f32(i * i) / (2.0 * gu.sigma * gu.sigma));
    let off = gu.dir * px * f32(i);
    s += w * (textureSampleLevel(gpic, gsmooth, uv + off, 0.0) + textureSampleLevel(gpic, gsmooth, uv - off, 0.0));
    total += 2.0 * w;
  }
  return s / total;
}
// the glow stretched over the picture
@fragment
fn fs_gshow(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let v = textureSampleLevel(gpic, gsmooth, at.xy / (su.res * su.dpr), 0.0);
  // strength below 0: every character's shadow laid over the last, as a canvas
  // does (shadows that overlap add up to less than their sum)
  if (gu.strength < 0.0) { return v * ((1.0 - exp(-v.a)) / max(v.a, 1e-4)); }
  return v * gu.strength;
}
