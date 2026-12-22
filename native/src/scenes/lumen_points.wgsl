// What the shaders of things that make their own light share (after
// points.wgsl): smooth noise in space, and a bell-curve number of a point's own.
// lumen.rs has the same two in Rust: keep them in step.

fn lump(p: vec3f) -> f32 { // 0..1
  let i = floor(p);
  var f = p - i;
  f = f * f * (3.0 - 2.0 * f);
  let k = vec3i(i) + 100;
  let a = mix(mix(hash3(k.x, k.y, k.z), hash3(k.x + 1, k.y, k.z), f.x), mix(hash3(k.x, k.y + 1, k.z), hash3(k.x + 1, k.y + 1, k.z), f.x), f.y);
  let b = mix(mix(hash3(k.x, k.y, k.z + 1), hash3(k.x + 1, k.y, k.z + 1), f.x), mix(hash3(k.x, k.y + 1, k.z + 1), hash3(k.x + 1, k.y + 1, k.z + 1), f.x), f.y);
  return mix(a, b, f.z);
}
fn gauss(i: i32, k: i32) -> f32 {
  return sqrt(-2.0 * log(1.0 - 0.9999 * hash3(i, k, 1))) * cos(TAU * hash3(i, k, 2));
}
