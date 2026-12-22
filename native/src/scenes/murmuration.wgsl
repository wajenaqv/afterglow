// The murmuration's birds (points.wgsl vs_point): every bird has its own fixed
// place in a ball; the ball turns, is bent and folded by a few slow waves
// (shape(), the same in murmuration.rs and murmuration/cpu.rs: keep the three in
// step), and is lit by a sun low behind the trees.
// x[1] the birds' clock, the flock's size, a bird's gain, the flash
// x[2] the flock's middle (screen heights), how many marks
// x[3] towards the sun: right, down, away   x[4..6] the shade, sun and hot colours
// from x[7], two to a mark: its place, reach and kind; its colour and strength
//   kind 0, a waiting app's knot: a place on the screen
//   kind 1, a message's ripple: a place in the ball it spreads from

fn shape(q: vec3f) -> vec3f {
  let t = pu.x[1].x;
  let n = (q.x - 0.45 * sin(t * 0.061 + 1.0)) / 0.34;
  let pinch = 1.0 - 0.62 * (0.5 + 0.5 * sin(t * 0.083)) * exp(-n * n);
  var p = q * vec3f(0.43 + 0.06 * sin(t * 0.09), 0.19 * pinch, 0.24 * pinch);
  p.y += 0.12 * sin(p.x * 6.0 - t * 0.23);
  p.x += 0.07 * sin(p.y * 9.0 + t * 0.17 + 1.0);
  p.z += 0.13 * sin(p.x * 6.5 + t * 0.19);
  p.y += 0.055 * sin(p.z * 13.0 + p.x * 7.0 - t * 0.31);
  p.x += 0.045 * sin(p.z * 11.0 - t * 0.27);
  let a = 0.75 * sin(t * 0.053);
  let b = -0.18 + 0.32 * sin(t * 0.041 + 2.0);
  p = vec3f(p.x * cos(a) + p.z * sin(a), p.y, p.z * cos(a) - p.x * sin(a));
  return vec3f(p.x * cos(b) - p.y * sin(b), p.x * sin(b) + p.y * cos(b), p.z);
}

@vertex
fn vs_point(@builtin(vertex_index) vi: u32) -> PV {
  let i = i32(vi);
  let t = pu.x[1].x;
  let size = pu.x[1].y;
  var r = pow(hash3(i, 1, 0), 0.36);
  let h = hash3(i, 2, 0) * 2.0 - 1.0;
  if (i % 40 == 0) { // stragglers
    r *= 1.0 + 0.45 * hash3(i, 4, 0);
  }
  // the birds stream round the shape
  let an = hash3(i, 3, 0) * TAU + t * (0.1 + 0.05 * hash3(i, 5, 0));
  let s = sqrt(1.0 - h * h);
  let q = r * vec3f(s * cos(an), s * sin(an), h);
  var p = shape(q);
  // each bird wavers a little on its own
  let own = hash3(i, 8, 0) * TAU;
  p += vec3f(0.0035 * sin(t * 0.9 + own), 0.0035 * cos(t * 0.8 + own * 1.7), 0.0);
  let place = pu.x[2].xy + p.xy * size / (1.0 + 0.55 * p.z);

  // how the folds stretch the ball just here; with it, the sun's direction back
  // in the ball, and so how much of the flock lies between this bird and the sun
  let dx = shape(q + vec3f(0.01, 0.0, 0.0)) - shape(q - vec3f(0.01, 0.0, 0.0));
  let dy = shape(q + vec3f(0.0, 0.01, 0.0)) - shape(q - vec3f(0.0, 0.01, 0.0));
  let dz = shape(q + vec3f(0.0, 0.0, 0.01)) - shape(q - vec3f(0.0, 0.0, 0.01));
  let u = cross(dy, dz);
  let v = cross(dz, dx);
  let w = cross(dx, dy);
  let to = pu.x[3].xyz;
  let l = normalize(vec3f(dot(u, to), dot(v, to), dot(w, to)) * select(-1.0, 1.0, dot(dx, u) >= 0.0));
  let b = dot(q, l);
  let deep = sqrt(max(0.0, b * b + 1.0 - min(1.0, r * r))) - b;
  // thin edges, seen side on, let the light through
  let nz = abs(normalize(q.x * u + q.y * v + q.z * w).z);
  let edge = smoothstep(0.55, 1.0, r) * (1.0 - nz) * (1.0 - nz);
  let sun = min(1.0, exp(-1.9 * deep) * (1.0 + 0.9 * edge));
  // a wave runs through as the birds bank: their wings catch the light, then turn dark
  let wave = 0.5 + 0.5 * sin(q.x * 6.5 + 1.8 * q.y + 1.2 * sin(q.z * 2.0 + t * 0.1) - t * 0.9);
  let bank = 0.55 + 0.75 * wave * wave * wave;
  var c = mix(pu.x[4].rgb, pu.x[5].rgb, smoothstep(0.04, 0.5, sun));
  c = mix(c, pu.x[6].rgb, smoothstep(0.55, 1.0, sun) * (0.45 + 0.55 * wave));
  var e = (0.3 + 0.35 * edge + 2.9 * sun * bank) * (0.5 + hash3(i, 6, 0)) * (1.0 - 0.6 * p.z);
  if (r > 1.0) { // the stragglers don't outshine the flock
    e *= 0.45;
  }

  // the marks: messages' ripples and waiting apps' knots
  var dim = 1.0;
  var held = 0.0;
  for (var n = 0; n < i32(pu.x[2].z); n++) {
    let m = pu.x[7 + 2 * n];
    let hue = pu.x[8 + 2 * n];
    if (m.w < 0.5) {
      // every bird passing through a knot's place takes its colour; fewer take it
      // further out, so it thins into single lit birds. The birds round it dim, so
      // it stands out whatever colour the flock is
      let d = length(place - m.xy) / (m.z * size);
      let k = min(1.0, smoothstep(-0.12, 0.12, exp(-d * d) - 0.06 - 0.94 * hash3(i, 7, 0)) * hue.w);
      c = mix(c, hue.rgb, k);
      e = mix(e, 1.35 + 0.42 * min(e, 2.6), 0.9 * k);
      dim *= 1.0 - 0.72 * min(1.0, hue.w) * exp(-d * d / 4.5);
      held = max(held, k);
    } else {
      let front = m.z - length((q - vec3f(m.xy, 0.0)) * vec3f(1.0, 0.62, 0.62));
      var k = smoothstep(0.0, 0.16, front) * exp(-max(front, 0.0) / 0.85) + 0.7 * exp(-front * front / 0.01);
      k = min(1.0, k * hue.w);
      c = mix(c, hue.rgb, min(1.0, 1.6 * k));
      e = mix(e, 2.4, 0.9 * k);
    }
  }
  e *= mix(dim, 1.0, held);
  return PV(cellPos(place), c * e * pu.x[1].z * (1.0 + 1.1 * pu.x[1].w));
}
