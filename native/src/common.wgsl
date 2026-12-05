// What every native wallpaper's shader starts with: the full-screen triangle,
// common.js hash() and the value noise, and how heavy a glyph is drawn.

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  // one triangle that covers the screen
  return vec4f(select(-1.0, 3.0, i == 1u), select(-1.0, 3.0, i == 2u), 0.0, 1.0);
}

// ---- noise: common.js hash() and sheen.js vn() ----
fn hash3(x: i32, y: i32, z: i32) -> f32 {
  var h = bitcast<u32>(x) * 374761393u + bitcast<u32>(y) * 668265263u + bitcast<u32>(z) * 2147483647u;
  h = (h ^ (h >> 13u)) * 1274126177u;
  h = h ^ (h >> 16u);
  return f32(h) / 4294967296.0;
}
const TAU = 6.2831853;
fn vn(x: f32, y: f32, s: i32) -> f32 {
  let i = i32(floor(x));
  let j = i32(floor(y));
  let fx = x - floor(x);
  let fy = y - floor(y);
  let a = hash3(i, j, s);
  let b = hash3(i + 1, j, s);
  let c = hash3(i, j + 1, s);
  let d = hash3(i + 1, j + 1, s);
  let uu = fx * fx * (3.0 - 2.0 * fx);
  let v = fy * fy * (3.0 - 2.0 * fy);
  return a + (b - a) * uu + (c - a) * v + (a - b - c + d) * uu * v;
}
// the same with a smoother blend between lattice points
fn vnq(x: f32, y: f32, s: i32) -> f32 {
  let i = i32(floor(x));
  let j = i32(floor(y));
  let fx = x - floor(x);
  let fy = y - floor(y);
  let a = hash3(i, j, s);
  let b = hash3(i + 1, j, s);
  let c = hash3(i, j + 1, s);
  let d = hash3(i + 1, j + 1, s);
  let uu = fx * fx * fx * (fx * (fx * 6.0 - 15.0) + 10.0);
  let v = fy * fy * fy * (fy * (fy * 6.0 - 15.0) + 10.0);
  return a + (b - a) * uu + (c - a) * v + (a - b - c + d) * uu * v;
}

// Chrome draws light text heavier the brighter its colour: a glyph's coverage
// `raw` for ink of colour q, with the two powers in `ink` (gpu.rs INK)
fn glyphCover(raw: f32, q: vec3f, ink: vec2f) -> f32 {
  return pow(raw, mix(ink.x, ink.y, dot(q, vec3f(0.2126, 0.7152, 0.0722))));
}
