// The manta's points (after points.wgsl and lumen_points.wgsl): specks in the
// water, its skin, tail and horns, and the sparks its wingtips leave behind.
// manta/cpu.rs does the same on the CPU: keep the two in step.
// x[1] the clock, the manta's size, a point's gain, the flash
// x[2] its middle (screen heights), where in a beat its wings are, how far they swing
// x[3..5] its turn, a row each; and in their last places the screen's width and how many marks
// x[6..8] its body's colour, its wingtips', the running light's
// from x[9], two to a mark: its place and kind; its colour and strength
//   kind 0, a waiting app's stretch of a wing's front edge: where along the wings (-1..1)
//   kind 1, a message spreading from the heart: how far it has come

fn front(s: f32) -> f32 { return 0.42 - 0.08 * s - 0.62 * pow(s, 2.1); }
fn back(s: f32) -> f32 { return -0.52 - 0.06 * exp(-s * s / 0.006) + 1.02 * s * s / (s + 0.1) - 0.75 * s * s; }
fn flap(s: f32, v: f32) -> f32 {
  return pu.x[2].w * pow(s, 1.55) * sin(pu.x[2].z - 1.5 * s - 0.5 * v * (1.0 - s)) + 0.05 * s;
}
fn sheet(u: f32, v: f32, side: f32) -> vec3f { // right, up, forward
  let s = max(abs(u), 1e-5);
  let deep = 0.105 * exp(-(s / 0.23) * (s / 0.23)) + 0.012 * (1.0 - s);
  let slope = pu.x[2].w * 1.55 * pow(s + 0.02, 0.55) * sin(pu.x[2].z - 1.5 * s);
  let y = flap(s, v) + side * deep * sqrt(max(0.0, sin(3.14159265 * pow(max(v, 1e-6), 0.75))));
  let x = s - 0.16 * s * min(1.0, slope * slope);
  return vec3f(select(x, -x, u < 0.0), y, mix(front(s), back(s), v) - 0.05 * y * s);
}
fn turned(p: vec3f) -> vec3f {
  return vec3f(dot(pu.x[3].xyz, p), dot(pu.x[4].xyz, p), dot(pu.x[5].xyz, p));
}
fn sq(x: f32) -> f32 { return x * x; }

@vertex
fn vs_point(@builtin(vertex_index) vi: u32) -> PV {
  let i = i32(vi);
  let t = pu.x[1].x;
  let beat = pu.x[2].z;
  let swing = pu.x[2].w;
  let body = pu.x[6].rgb;
  let tip = pu.x[7].rgb;
  let bright = pu.x[8].rgb;
  let a = hash3(i, 1, 0);
  let b = hash3(i, 2, 0);
  let c = hash3(i, 3, 0);
  if (i < SPECKS) { // passing as it swims
    let near = 0.4 + 0.6 * c;
    let at = fract(vec2f(a, b) + t * vec2f(0.006, 0.0085) * near);
    return PV(cellPos(vec2f(at.x * pu.x[3].w, at.y)), body * (0.05 + 0.16 * near * near * hash3(i, 4, 0)));
  }
  var p: vec3f;
  var col = body;
  var e: f32;
  var u = 0.0; // where along the wings it is, for the marks
  var skin = 0.0; // how much of a waiting app's light it takes besides its own
  var held = 0.0; // how much it takes a waiting app's colour: most on the wing's front edge
  let kind = i % 40;
  if (kind == 3) { // sparks, each where the wingtip was when it let go
    let ago = 7.0 * b * b;
    let s = 1.0 - 0.45 * c * c;
    u = select(-s, s, i / 40 % 2 == 0);
    let then = swing * pow(s, 1.55) * sin(beat - RATE * ago - 1.5 * s) + 0.05 * s;
    p = vec3f(0.95 * u, then, back(s) - 0.135 * ago) + (0.012 + 0.018 * ago) * vec3f(gauss(i, 4), gauss(i, 5), gauss(i, 6));
    let one = hash3(i, 8, 0);
    e = 7.8 * one * one * one * exp(-ago / 2.2) * smoothstep(0.55, 1.0, s) * (0.7 + 0.3 * sin(t * 2.0 + a * 50.0));
    col = mix(tip, bright, 0.5 * exp(-ago));
  } else if (kind == 0) { // the tail: a long thin whip, following the beat late
    p = vec3f(0.16 * a * sin(t * 0.31 - 2.6 * a), -0.2 * a * swing * sin(beat - 2.6 * a), -0.56 - 0.76 * a) + 0.0025 * vec3f(gauss(i, 4), gauss(i, 5), 0.0);
    e = (1.0 - 0.9 * a) * (0.55 + 0.45 * cos(a * 90.0));
  } else if (kind == 1) { // the two horns in front of its mouth, curling in and down
    let side = select(1.0, -1.0, b < 0.5);
    let w = 0.05 * (1.0 - 0.85 * a) * (2.0 * c - 1.0);
    let roll = 1.9 * a;
    p = vec3f(side * (0.15 + 0.05 * sin(roll) - 0.075 * a * a) + w * cos(roll), flap(0.12, 0.0) - 0.09 * a * a + 0.6 * w * sin(roll), 0.36 + 0.24 * sin(0.85 * roll));
    e = 0.3 + 0.95 * sq(sq(2.0 * c - 1.0)) + 0.5 * a * a;
    col = mix(body, tip, 0.25 + 0.65 * a);
  } else { // its skin, top and belly
    u = 2.0 * a - 1.0;
    let s = max(abs(u), 1e-5);
    let v = b;
    let top = f32(1 - i % 2);
    let side = 2.0 * top - 1.0;
    p = sheet(u, v, side);
    let over = sheet(min(u + 0.012, 1.0), v, side) - sheet(max(u - 0.012, -1.0), v, side);
    let along = sheet(u, min(v + 0.012, 1.0), side) - sheet(u, max(v - 0.012, 0.0), side);
    let n = turned(normalize(cross(over, along) + vec3f(0.0, 1e-7, 0.0)));
    let rim = pow(max(0.0, 1.0 - abs(n.z)), 2.4);
    let chord = (front(s) - back(s)) / 0.6; // the points crowd where the wing is narrow
    held = exp(-0.6 * v * chord / BACK);
    let lead = exp(-v * chord / 0.035);
    let trail = exp(-(1.0 - v) * chord / 0.03);
    // fine ribs fanning out to the wing's edge, broken into dots
    let rib = pow(0.5 + 0.5 * cos(v * 62.8), 9.0) * smoothstep(0.14, 0.4, s) * (0.35 + 0.65 * sq(0.5 + 0.5 * cos(s * 120.0 + floor(v * 10.0 + 0.5) * 2.4)));
    let cloudy = lump(vec3f(u * 5.0 + 20.0, v * 4.0, side + 3.0)); // its skin is not even
    // the light running out along the wings: it leaves the heart as they start down
    let run = exp(-sq((s - fract(beat / TAU + 0.1) * 1.7 + 0.15) / 0.16)) * (1.0 - 0.4 * s);
    // a pale hook on each shoulder, and the spine, a line of beads brightest at the heart
    let hook = top * exp(-sq((v - 0.2 - 1.6 * sq(s - 0.16)) / 0.035)) * smoothstep(0.05, 0.1, s) * (1.0 - smoothstep(0.2, 0.36, s));
    let spine = top * exp(-sq(s / (0.034 - 0.02 * v))) * smoothstep(0.1, 0.32, v) * (1.0 - smoothstep(0.4, 1.0, v)) * (0.35 + 0.65 * sq(0.5 + 0.5 * cos(v * 70.0)));
    let heart = top * exp(-sq(s / 0.07) - sq((v - 0.36) / 0.16)) * (0.75 + 0.25 * cos(beat));
    skin = chord * (0.6 + 0.8 * c);
    e = skin * (0.012 + 0.07 * cloudy * cloudy + 0.6 * rim * (0.5 + cloudy) + 0.75 * rib + run * (0.06 + 2.0 * rib + 0.45 * rim) + 0.8 * hook + 0.95 * spine + 0.65 * heart + 2.0 * lead + (0.9 + run) * trail);
    col = mix(body, tip, smoothstep(0.15, 0.95, s));
    col = mix(col, bright, clamp(0.6 * run * (rib + rim) + 0.45 * lead + 0.5 * hook + 0.5 * spine + 0.55 * heart, 0.0, 0.85));
  }
  let q = turned(p);
  for (var n = 0; n < i32(pu.x[4].w); n++) {
    let m = pu.x[9 + 2 * n];
    let hue = pu.x[10 + 2 * n];
    var k = 0.0;
    var mixed = 0.0;
    if (m.y > 0.5) {
      let d = m.x - abs(u);
      k = min(1.0, smoothstep(-0.04, 0.1, d) * exp(-max(d, 0.0) / 1.3) * hue.w);
      e *= 1.0 + 0.7 * k;
      mixed = min(1.0, 1.25 * k);
    } else {
      k = min(1.0, exp(-sq((u - m.x) / BAND)) * hue.w);
      mixed = held * min(1.0, 1.25 * k);
      k *= held;
      e = e * (1.0 + 0.9 * k) + 0.2 * skin * k;
    }
    col = mix(col, hue.rgb, mixed);
  }
  let at = pu.x[2].xy + pu.x[1].y * vec2f(q.x, -q.y) / (1.0 - 0.16 * q.z);
  return PV(cellPos(at), col * e * (1.0 + 0.22 * q.z) * pu.x[1].z * (1.0 + 0.8 * pu.x[1].w));
}
