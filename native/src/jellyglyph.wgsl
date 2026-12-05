// The jellyfish's glow and characters (src/wallpapers/jellyfish-gl.js BLUR_FS
// and GLYPH_FS). The light of every sample is already in `light` (colour times
// weight, weight) and `tentT` (how much of it is tentacle), one texel a cell.
//   fs_blur_x, fs_blur_y   a 7 x 5 box blur of the light: the glow round each jelly
//   fs_glyph               per cell: tone-map the light, pick colour and character
// x[0]: the hover scramble: cursor x, y (CSS px), radius, amount; x[1].x: its 90 ms time bucket

struct U {
  cell: vec2f,
  res: vec2f,
  t: f32,
  flash: f32,
  n: f32,
  dpr: f32,
  atlas: vec2f,
  ink: vec2f,
  x: array<vec4f, 2>,
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var light: texture_2d<f32>;
@group(0) @binding(2) var tentT: texture_2d<f32>;
@group(0) @binding(3) var glowT: texture_2d<f32>;
@group(0) @binding(4) var atlas: texture_2d<f32>;
@group(0) @binding(5) var tmp: texture_2d<f32>;

// a sum over a window, divided by its full size (cells off the edge add nothing)
@fragment
fn fs_blur_x(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let p = vec2i(pos.xy);
  let size = vec2i(textureDimensions(light));
  var s = vec4f(0.0);
  for (var d = -3; d <= 3; d++) {
    let q = p + vec2i(d, 0);
    if (q.x >= 0 && q.x < size.x) {
      s += textureLoad(light, q, 0);
    }
  }
  return s / 7.0;
}
@fragment
fn fs_blur_y(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let p = vec2i(pos.xy);
  let size = vec2i(textureDimensions(tmp));
  var s = vec4f(0.0);
  for (var d = -2; d <= 2; d++) {
    let q = p + vec2i(0, d);
    if (q.y >= 0 && q.y < size.y) {
      s += textureLoad(tmp, q, 0);
    }
  }
  return s / 5.0;
}

fn hash21(p0: vec2f) -> f32 {
  var p = fract(p0 * vec2f(123.34, 456.21));
  p += dot(p, p + 45.32);
  return fract(p.x * p.y);
}

@fragment
fn fs_glyph(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let css = pos.xy / u.dpr;
  let cell = vec2i(floor(css / u.cell));
  let size = vec2i(textureDimensions(light));
  if (cell.x >= size.x || cell.y >= size.y) {
    return vec4f(0.0, 0.0, 0.0, 1.0);
  }
  let own4 = textureLoad(light, cell, 0);
  let halo = textureLoad(glowT, cell, 0);
  let tent = textureLoad(tentT, cell, 0).r;
  let own = own4.a;
  let a = own + halo.a * 0.7;
  if (a < 0.03) {
    return vec4f(0.0, 0.0, 0.0, 1.0);
  }
  let L = 1.0 - exp(-a * 1.3); // tone-map summed light to 0..1
  if (L < 0.05) {
    return vec4f(0.0, 0.0, 0.0, 1.0);
  }
  let c0 = (own4.rgb + halo.rgb * 0.7) / a * 255.0;
  let hot = max(0.0, L - 0.75) * 2.0; // brightest spots run towards white
  let f = 0.25 + 0.95 * L;
  var c = c0 * f + (vec3f(255.0) - c0 * f) * hot * 0.6;
  c = clamp(floor(c / 6.0 + 0.5) * 6.0, vec3f(0.0), vec3f(255.0)); // colours in steps of 6
  // atlas slots: 0-3 glow specks . ' ` :   4-7 tentacle strokes | ! : ;   8-18 the ramp
  var g: f32;
  if (own < a * 0.35) {
    g = min(3.0, floor(L * 2.0 * 4.0));
  } else if (tent > own * 0.6) {
    g = 4.0 + min(3.0, floor((1.0 - L) * 4.0));
  } else {
    g = 8.0 + clamp(floor(L * 11.0 + 0.5), 1.0, 11.0) - 1.0;
  }
  // hover: cells near the cursor dissolve into shading blocks (slots 19-21),
  // picked by brightness with a little jitter
  let scr = u.x[0];
  if (scr.w > 0.0) {
    let d = length((vec2f(cell) + 0.5) * u.cell - scr.xy) / scr.z;
    if (d < 1.0 && hash21(vec2f(cell) + u.x[1].x * 0.618) < scr.w * (1.0 - d * d)) {
      g = 19.0 + clamp(floor(L * 3.0 + (hash21(vec2f(cell) * 1.37 + u.x[1].x * 0.31) - 0.5) * 0.8), 0.0, 2.0);
    }
  }
  let loc = (css - vec2f(cell) * u.cell) * u.dpr;
  let q = c / 255.0;
  let raw = textureLoad(atlas, vec2i(i32(g * u.atlas.x + loc.x), i32(loc.y)), 0).r;
  return vec4f(q * glyphCover(raw, q, u.ink), 1.0);
}
