// The points' added-up light into characters (points-gl.js POINTS_GLSL and
// attractor-gl.js lookGLSL). Points add up without limit: held below full. The
// light is colour x ink, so no step shows where the character changes.
// u.x[0]: the look: w (side weight of the blur), k (unsharp mask), E, G
// u.x[1]: speck (0: the first look, a plain 1 2 1 blur), where the white starts

@group(0) @binding(3) var acc: texture_2d<f32>;

// how much of its cell each character of ".:;+*voX#%@" covers
const INK = array<f32, 11>(0.052, 0.092, 0.124, 0.184, 0.213, 0.234, 0.284, 0.325, 0.349, 0.363, 0.461);

fn sampleCell(P: vec2f, at: vec2i) -> vec4f {
  let size = vec2i(textureDimensions(acc));
  let w = u.x[0].x;
  let k = u.x[0].y;
  let speck = u.x[1].x;
  var k3 = array<f32, 3>(w, 1.0 - 2.0 * w, w);
  var k5 = array<f32, 5>(0.0625, 0.25, 0.375, 0.25, 0.0625);
  var near = vec3f(0.0);
  var wide = vec3f(0.0);
  for (var y = -2; y <= 2; y++) {
    for (var x = -2; x <= 2; x++) {
      let j = at + vec2i(x, y);
      if (j.x < 0 || j.y < 0 || j.x >= size.x || j.y >= size.y) {
        continue;
      }
      let v = textureLoad(acc, j, 0).rgb;
      wide += v * k5[x + 2] * k5[y + 2];
      if (abs(x) <= 1 && abs(y) <= 1) {
        near += v * k3[x + 1] * k3[y + 1];
      }
    }
  }
  let s = max((1.0 + k) * near - k * wide, vec3f(0.0));
  let top = max(s.r, max(s.g, s.b));
  if (top <= 0.0) {
    return vec4f(0.0);
  }
  let full = 1.0 - exp(-top * u.x[0].z);
  let tone = 0.44 * pow(full, u.x[0].w);
  var ink = INK;
  var n = 0;
  var lift = 0.8;
  if (speck <= 0.0) {
    // the first look: a dithered cut-off for the faintest light
    if (tone < 0.008 + 0.016 * hash3(at.x, at.y, 5)) {
      return vec4f(0.0);
    }
    while (n < 10 && ink[n] < tone * 1.2) {
      n++;
    }
    lift = min(1.0, tone / ink[n]);
  } else if (tone < speck) {
    // light under `speck` is a '.' in some cells, fewer the fainter it is
    if (hash3(at.x, at.y, 5) >= pow(tone / speck, 1.5)) {
      return vec4f(0.0);
    }
  } else {
    while (n < 10 && ink[n] < tone * 1.2) {
      n++;
    }
    lift = min(1.0, tone / ink[n]);
  }
  var c = s / top;
  c += (1.0 - c) * 0.3 * smoothstep(u.x[1].y, 1.0, full);
  c = clamp(c * lift + (hash3(at.x, at.y, 7) - 0.5) / 63.0, vec3f(0.0), vec3f(1.0));
  return vec4f(floor(c * 63.0 + 0.5) * 4.0 / 255.0, f32(n) + 1.0);
}
