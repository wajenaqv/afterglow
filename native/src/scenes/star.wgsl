// The star's points (after points.wgsl and lumen_points.wgsl): some spread evenly
// over the screen, each showing how the star burns where it lands, and the arcades:
// rows of fine arches standing on its edge. star/cpu.rs does the same on the CPU:
// keep the two in step.
// x[1] the clock, the star's size, a point's gain, the flash
// x[2] its middle (screen heights), how many arcades, the screen's width
// x[3..5] the colours: deep, edge, hot
// from x[6], two to an arcade: where on the edge (an angle), half the distance between
//   its feet, how high it stands (star radii), and how far its colour has spread along
//   the edge (below 0: one of the star's own, and which); its colour and strength

// bright threads and dark lanes over the face, slowly changing
fn threads(at: vec3f, t: f32) -> f32 {
  let p = at + 0.1 * vec3f(lump(at * 6.0 + vec3f(0.0, 0.0, 0.06 * t)), lump(at * 6.0 + vec3f(7.0, 0.05 * t, 0.0)), lump(at * 6.0 + vec3f(0.04 * t, 13.0, 0.0)));
  let a = 1.0 - abs(2.0 * lump(p * 13.0 + vec3f(0.0, 0.05 * t, 3.0)) - 1.0);
  let b = 1.0 - abs(2.0 * lump(p * 31.0 - vec3f(0.08 * t, 0.0, 5.0)) - 1.0);
  return a * a * a * a * (0.4 + 0.9 * b * b);
}

// a point of an arcade: seven arches one behind the other, seen a little from the side
fn arcade(i: i32, n: i32) -> PV {
  let m = pu.x[6 + 2 * n];
  let hue = pu.x[7 + 2 * n];
  let t = pu.x[1].x;
  let own = m.w < 0.0;
  if (m.z < 0.0005) { // settled: only its glow on the edge is left
    return PV(vec4f(2.0, 2.0, 0.0, 1.0), vec3f(0.0));
  }
  let strength = hue.w * select(min(1.0, m.z / 0.05), 1.0, own);
  let which = select(i32(abs(m.x) * 97.0), i32(-m.w), own);
  let s = hash3(i, 1, 0);
  let row = floor(hash3(i, 2, 0) * 7.0);
  let j = row / 6.0;
  let q = hash3(i32(row), which, 3);
  let up = sin(PI * s);
  let dir = vec2f(cos(m.x), sin(m.x));
  let lean = select(-1.0, 1.0, hash3(which, 5, 3) > 0.5);
  let deep = -0.08 + 0.42 * j; // towards us
  let high = m.z * (0.62 + 0.38 * sin(PI * (0.15 + 0.8 * j)) + 0.16 * (q - 0.5));
  let side = lean * m.y * 1.25 * (j - 0.5) - m.y * (0.85 + 0.3 * q) * cos(PI * s) + lean * 0.12 * m.z * up * up + 0.004 * sin(t * 0.3 + j * 9.0) * up;
  let r = sqrt(max(0.0, 1.0 - deep * deep - side * side)) + high * pow(up, 0.8);
  let p = dir * r + vec2f(-dir.y, dir.x) * side + 0.0007 * vec2f(gauss(i, 4), gauss(i, 6));
  if (deep < 0.0 && length(p) < 1.0) { // behind the star
    return PV(vec4f(2.0, 2.0, 0.0, 1.0), vec3f(0.0));
  }
  let wave = 0.5 + 0.5 * sin(s * 8.0 - t * 0.8 + q * 40.0);
  let run = wave * wave * wave;
  let feet = exp(-min(s, 1.0 - s) / 0.1);
  let hot = mix(hue.rgb, pu.x[5].rgb, 0.75);
  let c = mix(hue.rgb, hot, clamp(0.8 * feet + select(0.25, 0.6, own) * run, 0.0, 1.0));
  return PV(cellPos(pu.x[2].xy + pu.x[1].y * p), c * strength * (0.35 + 0.9 * run + 0.9 * feet) * (0.5 + 0.8 * q) * 0.15 * (1.0 + 0.8 * pu.x[1].w));
}

@vertex
fn vs_point(@builtin(vertex_index) vi: u32) -> PV {
  let i = i32(vi);
  if (i >= FACE) {
    return arcade((i - FACE) % ARCADE, (i - FACE) / ARCADE);
  }
  let t = pu.x[1].x;
  let deep = pu.x[3].rgb;
  let edge_colour = pu.x[4].rgb;
  let hot = pu.x[5].rgb;
  let at = vec2f(hash3(i, 1, 0) * pu.x[2].w, hash3(i, 2, 0));
  let p = (at - pu.x[2].xy) / pu.x[1].y;
  let r = length(p);
  let an = atan2(p.y, p.x);
  let h = r - 1.0;
  let roll = t * ROLL;
  let uneven = lump(vec3f(5.0 * cos(an - roll), 5.0 * sin(an - roll), 0.02 * t) + 40.0); // the edge burns unevenly
  var e: f32;
  var near: f32;
  var c: vec3f;
  if (h < 0.0) {
    let on = vec3f(p.x * cos(roll) + p.y * sin(roll), p.y * cos(roll) - p.x * sin(roll), sqrt(max(0.0, 1.0 - r * r)));
    let g = threads(on, t);
    let live = smoothstep(0.45, 0.72, lump(on * 4.5 + 20.0)); // the more active regions
    let edge = exp(h / 0.0055);
    let rim = exp(h / 0.035);
    let fade = exp(h / 0.16);
    near = max(edge, 0.8 * rim);
    e = edge * (0.7 + 1.3 * uneven) + rim * (0.18 + 0.4 * uneven + 0.9 * g) + fade * (0.05 + 1.5 * g * (0.25 + live) + 0.12 * live);
    c = mix(deep, edge_colour, clamp(1.1 * rim + 1.3 * g * (0.3 + live) * fade, 0.0, 1.0));
    c = mix(c, hot, clamp(0.85 * edge + 0.9 * g * live * fade, 0.0, 0.9));
  } else {
    // thin rays, drifting outwards
    let ray = lump(vec3f((an - roll) * 26.0, 3.0, 0.03 * t) + 60.0);
    let fine = lump(vec3f((an - roll) * 95.0, h * 9.0 - t * 0.12, 9.0) + 60.0);
    near = exp(-h / 0.03);
    e = 0.95 * exp(-h / 0.0055) * (0.5 + uneven) + 0.62 * exp(-h / (0.012 + 0.075 * ray * ray * (0.4 + uneven))) * (0.3 + 1.1 * fine * fine);
    c = mix(hot, mix(edge_colour, deep, smoothstep(0.01, 0.11, h)), smoothstep(0.0, 0.012, h));
  }
  if (e < 0.01) {
    return PV(vec4f(2.0, 2.0, 0.0, 1.0), vec3f(0.0));
  }
  for (var n = 0; n < i32(pu.x[2].z); n++) { // the apps' arcades colour the edge they stand on
    let m = pu.x[6 + 2 * n];
    let hue = pu.x[7 + 2 * n];
    if (m.w >= 0.0) {
      let d = (an - m.x) / (0.6 * m.y + m.w);
      // as the arcade settles its colour reaches further, into the rays and the face
      let settled = 1.0 - min(1.0, m.z / 0.05);
      let k = min(1.0, mix(near, exp(-abs(h) / 0.07), settled) * exp(-d * d) * hue.w);
      c = mix(c, hue.rgb, (0.85 + 0.1 * settled) * k);
      e *= 1.0 + (0.5 + 0.7 * settled) * k;
    }
  }
  return PV(cellPos(at), c * e * (0.55 + 0.9 * hash3(i, 3, 0)) * pu.x[1].z * (1.0 + 0.8 * pu.x[1].w));
}
