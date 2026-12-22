// The murmuration's picture (after night.wgsl): the birds' light into
// characters, over the light in the air: the birds' own glow, blurred near and
// wide, and the last of the sunset behind a low line of trees.
// murmuration/cpu.rs does the same on the CPU: keep the two in step.
// u.x[0] the dusk's colour, the glow's strength   u.x[1] the high sky's colour
// u.x[2] cells between the blur's samples: near across, down, wide across, down

@group(0) @binding(3) var acc: texture_2d<f32>; // the birds' light, a texel a cell
@group(0) @binding(4) var blend: sampler;
@group(0) @binding(5) var from_tex: texture_2d<f32>;
@group(0) @binding(6) var near_tex: texture_2d<f32>;
@group(0) @binding(7) var wide_tex: texture_2d<f32>;
@group(0) @binding(8) var air_tex: texture_2d<f32>;

const SUN_X = 0.7; // where the sun went down, share of the width

fn bump(x: f32) -> f32 { // smooth 1D noise
  let i = i32(floor(x));
  var f = x - floor(x);
  f = f * f * (3.0 - 2.0 * f);
  return mix(hash3(i, 3, 1), hash3(i + 1, 3, 1), f);
}
// the trees' tops at x
fn trees(x: f32) -> f32 {
  return 0.975 - 0.04 * bump(x * 2.3) - 0.022 * bump(x * 13.0) - 0.012 * bump(x * 61.0);
}

fn blurred(pos: vec2f, step: vec2f) -> vec4f {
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
  return vec4f(s / w, 1.0);
}
@fragment
fn fs_near_x(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  return blurred(pos.xy, vec2f(u.x[2].x, 0.0));
}
@fragment
fn fs_near_y(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  return blurred(pos.xy, vec2f(0.0, u.x[2].y));
}
@fragment
fn fs_wide_x(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  return blurred(pos.xy, vec2f(u.x[2].z, 0.0));
}
@fragment
fn fs_wide_y(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  return blurred(pos.xy, vec2f(0.0, u.x[2].w));
}

// the light in the air, finer than the cells or the treetops turn to steps
@fragment
fn fs_air(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let cell = pos.xy / FINER;
  let uv = cell / vec2f(textureDimensions(near_tex));
  let P = cell * u.cell / u.res.y;
  var s = u.x[0].w * (0.2 * textureSampleLevel(near_tex, blend, uv, 0.0).rgb + 0.3 * textureSampleLevel(wide_tex, blend, uv, 0.0).rgb);
  let x = P.x * u.res.y / u.res.x - SUN_X;
  let up = max(0.0, 0.965 - P.y);
  let dusk = u.x[0].rgb * (0.75 * exp(-up / 0.03 - x * x / 0.03) + 0.32 * exp(-up / 0.085 - x * x / 0.13)) + u.x[1].rgb * 0.17 * exp(-up / 0.2 - x * x / 0.3);
  s += dusk * (1.0 + 0.5 * u.flash);
  s *= 1.0 - smoothstep(-0.004, 0.004, P.y - trees(P.x));
  return vec4f(1.0 - exp(-s), 1.0);
}

// how much of its cell each character of ".:;+*voX#%@" covers
const INK = array<f32, 11>(0.052, 0.092, 0.124, 0.184, 0.213, 0.234, 0.284, 0.325, 0.349, 0.363, 0.461);

// hardly blurred, so a lone bird stays a speck
fn sampleCell(P: vec2f, at: vec2i) -> vec4f {
  if (P.y > trees(P.x)) {
    return vec4f(0.0);
  }
  let size = vec2i(textureDimensions(acc));
  var s = vec3f(0.0);
  for (var y = -1; y <= 1; y++) {
    for (var x = -1; x <= 1; x++) {
      let j = at + vec2i(x, y);
      if (j.x < 0 || j.y < 0 || j.x >= size.x || j.y >= size.y) {
        continue;
      }
      s += textureLoad(acc, j, 0).rgb * select(0.08, 0.84, x == 0) * select(0.08, 0.84, y == 0);
    }
  }
  let x = P.x * u.res.y / u.res.x - SUN_X;
  s += u.x[0].rgb * 0.4 * exp(-(0.965 - P.y) / 0.04 - x * x / 0.09);
  let top = max(s.r, max(s.g, s.b));
  if (top <= 0.0) {
    return vec4f(0.0);
  }
  let full = 1.0 - exp(-top * 0.95);
  let tone = 0.44 * pow(full, 1.15);
  var ink = INK;
  var n = 0;
  var lift = 0.85;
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
  c += (1.0 - c) * 0.14 * smoothstep(0.75, 1.0, full);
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
