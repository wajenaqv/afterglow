// The picture of a thing that makes its own light (after night.wgsl): its
// points' added-up light into characters, over a soft glow of the same light.
// lumen/cpu.rs does the same on the CPU: keep the two in step.
// u.x[0] cells between the blur's samples, across and down; the glow's strength

@group(0) @binding(3) var acc: texture_2d<f32>; // the points' light, a texel a cell
@group(0) @binding(4) var blend: sampler;
@group(0) @binding(5) var from_tex: texture_2d<f32>;
@group(0) @binding(6) var air_tex: texture_2d<f32>;

fn blurred(pos: vec2f, step: vec2f) -> vec3f {
  let size = vec2f(textureDimensions(from_tex));
  var s = vec3f(0.0);
  var w = 0.0;
  for (var i = -8; i <= 8; i++) {
    let g = exp(-f32(i * i) / 22.0);
    let at = (pos + step * f32(i)) / size;
    if (at.x >= 0.0 && at.x <= 1.0 && at.y >= 0.0 && at.y <= 1.0) {
      s += textureSampleLevel(from_tex, blend, at, 0.0).rgb * g;
    }
    w += g;
  }
  return s / w;
}
@fragment
fn fs_across(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  return vec4f(blurred(pos.xy, vec2f(u.x[0].x, 0.0)), 1.0);
}
@fragment
fn fs_glow(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  return vec4f(0.6 * (1.0 - exp(-blurred(pos.xy, vec2f(0.0, u.x[0].y)) * u.x[0].z)), 1.0);
}

// how much of its cell each character of ".:;+*voX#%@" covers
const INK = array<f32, 11>(0.052, 0.092, 0.124, 0.184, 0.213, 0.234, 0.284, 0.325, 0.349, 0.363, 0.461);

// hardly blurred, so a lone point stays a speck
fn sampleCell(P: vec2f, at: vec2i) -> vec4f {
  let size = vec2i(textureDimensions(acc));
  var s = vec3f(0.0);
  for (var y = -1; y <= 1; y++) {
    for (var x = -1; x <= 1; x++) {
      let j = at + vec2i(x, y);
      if (j.x < 0 || j.y < 0 || j.x >= size.x || j.y >= size.y) {
        continue;
      }
      s += textureLoad(acc, j, 0).rgb * select(0.1, 0.8, x == 0) * select(0.1, 0.8, y == 0);
    }
  }
  let top = max(s.r, max(s.g, s.b));
  if (top <= 1e-6) {
    return vec4f(0.0);
  }
  let full = 1.0 - exp(-top * 0.95);
  let tone = 0.44 * pow(full, 1.1);
  var ink = INK;
  var n = 0;
  var lift = 0.8;
  if (tone < 0.05) {
    // faint light is a '.' in some cells, fewer the fainter it is
    if (hash3(at.x, at.y, 5) >= pow(tone / 0.05, 1.1)) {
      return vec4f(0.0);
    }
  } else {
    while (n < 10 && ink[n] < tone * 1.2) {
      n++;
    }
    lift = clamp(1.15 * tone / ink[n], 0.6, 1.0);
  }
  var c = s / top;
  c += (1.0 - c) * 0.22 * smoothstep(0.75, 1.0, full);
  return vec4f(floor(clamp(c * lift, vec3f(0.0), vec3f(1.0)) * 63.0 + 0.5) * 4.0 / 255.0, f32(n) + 1.0);
}

@fragment
fn fs_picture(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let css = pos.xy / u.dpr;
  let air = textureSampleLevel(air_tex, blend, css / (u.cell * vec2f(textureDimensions(light))), 0.0).rgb;
  // half a step of noise, or so faint a slope shows as bands
  let bg = max(air + (hash3(i32(pos.x), i32(pos.y), 9) - 0.5) / 255.0, vec3f(0.0));
  return vec4f(bg + cellColour(css) * (1.0 - 0.5 * bg), 1.0);
}
