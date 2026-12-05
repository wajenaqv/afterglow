// The attractor's points (src/wallpapers/attractor-gl.js): every vertex starts
// at its own fixed random spot and goes through the map some twenty times.
// x[1] the map's a b c d   x[2] cos, sin of the turn, the clock, the points' gain
// x[3] centre and scale (screen heights)   x[4], x[5] the two hues
// x[6] a thread: start, direction   x[7] its colour, and points in it (0 = the veils)
// x[8].x how many times a thread goes through the map

fn amap(p: vec2f) -> vec2f {
  let m = pu.x[1];
  return vec2f(sin(m.x * p.y) + m.z * cos(m.x * p.x), sin(m.y * p.x) + m.w * cos(m.y * p.y));
}

@vertex
fn vs_point(@builtin(vertex_index) vi: u32) -> PV {
  let id = i32(vi);
  let gain = pu.x[2].w;
  let thread = pu.x[7];
  var p: vec2f;
  var col: vec3f;
  if (thread.w > 0.5) {
    p = pu.x[6].xy + pu.x[6].zw * ((f32(id) + 0.5) / thread.w - 0.5);
    let steps = i32(pu.x[8].x + 0.5);
    for (var k = 0; k < steps; k++) {
      p = amap(p);
    }
    col = thread.rgb * gain;
  } else {
    p = vec2f(hash3(id, 1, 0), hash3(id, 2, 0)) * 2.0 - 1.0;
    var was = p;
    let n = 15 + id % 8;
    for (var k = 0; k < n; k++) {
      was = p;
      p = amap(p);
    }
    let h = 0.5 + 0.5 * sin(1.1 * (p.x - was.x) + 0.7 * (p.y - was.y) + 0.03 * pu.x[2].z);
    col = mix(pu.x[4].rgb, pu.x[5].rgb, h) * gain;
  }
  let rot = pu.x[2].xy;
  let s = pu.x[3].xy + vec2f(p.x * rot.x - p.y * rot.y, p.x * rot.y + p.y * rot.x) * pu.x[3].zw;
  return PV(cellPos(s), col);
}
