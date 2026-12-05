// Silk's points (src/wallpapers/silk-gl.js): the cloth is a surface made of
// points of light lying on its threads; where it turns edge-on they crowd
// together, so every fold draws its own bright line.
// x[1] the clock, the screen's aspect, the cloth's middle and width
// x[2] gain, how many patches, 1 for the drape, threads
// x[3], x[4] the two hues   x[5..17] patches: across, along, their sizes   x[17..29] their colour and strength

fn wander(a: f32, b: f32) -> f32 {
  return 0.5 * sin(a) + 0.3 * sin(1.7 * a + b) + 0.2 * sin(2.9 * a - 1.3 * b);
}

// v across, w along, 0..1 -> screen heights, and how near
fn cloth(v: f32, w: f32) -> vec3f {
  let s = v * 2.0 - 1.0;
  let t = pu.x[1].x;
  let cx = pu.x[1].z;
  let sx = pu.x[1].w;
  if (pu.x[2].z > 0.5) {
    let r = w * 1.35;
    let open = 0.1 + 0.95 * pow(r, 0.8);
    let ph = s * 9.5 + 0.9 * sin(r * 2.6 - t * 0.08 + s * 2.0) + t * 0.03;
    let an = s * 0.62 * (0.55 + 0.45 * r) + 0.05 * wander(r * 2.0 - t * 0.06, 3.0);
    return vec3f(
      cx + sx * (sin(an) * r * 1.05 + 0.075 * open * sin(ph) + 0.022 * open * sin(2.3 * ph + r * 3.0) + 0.04 * sin(t * 0.07 + r * 2.0)),
      -0.1 + cos(an) * r * 0.92 + 0.05 * open * cos(ph + 0.6) * r,
      cos(ph));
  }
  let y = w * 1.36 - 0.18;
  let f = 7.5 * s + 3.0 * y - t * 0.11;
  return vec3f(
    cx + sx * (0.16 * wander(y * 2.0 - t * 0.07, 1.0) + s * (0.36 + 0.07 * sin(y * 1.7 + t * 0.06)) + 0.1 * sin(f) + 0.05 * sin(15.0 * s - 4.2 * y + t * 0.08) + 0.02 * sin(29.0 * s + 5.0 * y)),
    y + 0.05 * sin(4.0 * s + 2.0 * y + t * 0.09),
    cos(f));
}

@vertex
fn vs_point(@builtin(vertex_index) vi: u32) -> PV {
  let t = pu.x[1].x;
  let aspect = pu.x[1].y;
  let threads = pu.x[2].w;
  // spread evenly (a low-discrepancy sequence), most of it on the threads
  let a = f32(vi * 3242174889u) / 4294967296.0;
  let w = f32(vi * 2447445414u) / 4294967296.0;
  let th = floor(a * threads);
  let v = (th + 0.2 + 0.6 * hash3(i32(vi), 1, 3)) / threads;
  let p = cloth(v, w);
  var e = pu.x[2].x * (0.35 + 0.65 * pow(0.5 + 0.5 * p.z, 1.6)) * (0.75 + 0.25 * sin(w * 9.0 + th * 0.31 - t * 0.25)) * smoothstep(0.1 * aspect, 0.34 * aspect, p.x);
  var c = mix(pu.x[3].rgb, pu.x[4].rgb, clamp(0.5 + 0.5 * wander(v * 3.2 + p.y * 1.4 + t * 0.04, 1.0), 0.0, 1.0));
  let patches = i32(pu.x[2].y + 0.5);
  for (var n = 0; n < patches; n++) {
    let at = pu.x[5 + n];
    let hue = pu.x[17 + n];
    let d = (vec2f(v, w) - at.xy) / at.zw;
    let k = min(1.0, hue.w * 1.6 * exp(-dot(d, d)));
    c = mix(c, hue.rgb, k);
    e *= 1.0 + 1.6 * k;
  }
  return PV(cellPos(p.xy), c * e);
}
