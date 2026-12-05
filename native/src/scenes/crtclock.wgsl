// The radar and scope clocks (src/wallpapers/crtclock.js). Units: screen
// heights, y down; angles run clockwise, 12 o'clock is -PI/2.
//   x[0] = centre x y, radius, mode (0 radar, 1 scope)
//   x[1] = sweep, hour angle, minute angle, second angle
//   x[2] = the scope's beam (how far along its path), the path's length, flash
//   x[3] = tint   x[4] = a message's colour, as strong as it is now
//   x[5] = the radar's new contact x y   x[6] = the background's light

const W0 = 0.0055; // line half-width
const HOT = vec3f(0.75, 0.86, 1.0); // a blip just hit: blue-white
const AMBER = vec3f(1.0, 0.6, 0.16); // its afterglow
const SCOPE_PERIOD = 1.6;

fn modp(a: f32, b: f32) -> f32 {
  return a - b * floor(a / b);
}
// distance to the segment a-b, and how far along it
fn seg(p: vec2f, a: vec2f, b: vec2f) -> vec2f {
  let pa = p - a;
  let ba = b - a;
  let h = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
  return vec2f(length(pa - ba * h), h);
}
fn lineF(d: f32) -> f32 {
  return exp(-(d / W0) * (d / W0)) + 0.22 * exp(-d / 0.018);
}
fn blip(P: vec2f, a: f32, br: f32, size: f32, strength: f32) -> vec3f {
  let b = u.x[0].xy + vec2f(cos(a), sin(a)) * br;
  let d = length(P - b);
  if (d > size * 7.0) { return vec3f(0.0); }
  let shape = select(exp(-(d - size) / (size * 0.7)), 1.0, d < size);
  let age = modp(u.x[1].x - a, TAU) / TAU * 60.0; // seconds since the sweep passed
  let hot = max(0.0, 1.0 - age / 0.8);
  let warm = 0.3 + 0.7 * exp(-age / 14.0); // never fades out: the time stays readable
  return HOT * (shape * hot * 1.6 * strength) + AMBER * (shape * warm * 1.1 * strength);
}
fn radarL(P: vec2f) -> vec3f {
  let R = u.x[0].z;
  let tint = u.x[3].rgb;
  let dv = P - u.x[0].xy;
  let r = length(dv);
  var col = vec3f(0.0);
  if (r > R * 1.3) { return col; }
  var ring = 0.0;
  for (var k = 1; k <= 3; k++) {
    let q = (r - R * f32(k) / 3.0) / W0;
    ring += exp(-q * q);
  }
  col += tint * (ring * 0.22);
  // the sweep and the glow it leaves behind it
  if (r < R) {
    let behind = modp(u.x[1].x - atan2(dv.y, dv.x), TAU);
    let nearD = min(behind, TAU - behind) * r;
    col += tint * (exp(-behind / 0.6) * 0.28 + exp(-(nearD / W0) * (nearD / W0)) * 0.85);
  }
  // blips: 12 hour marks, the hour, the minute, and a new contact
  for (var k = 0; k < 12; k++) {
    col += blip(P, f32(k) / 12.0 * TAU - 1.5707963, R * 0.92, R * 0.018, 0.6);
  }
  col += blip(P, u.x[1].y, R * 0.5, R * 0.065, 1.2);
  col += blip(P, u.x[1].z, R * 0.78, R * 0.048, 1.2);
  let cd = length(P - u.x[5].xy);
  let cs = R * 0.04;
  if (cd < cs * 7.0) {
    col += u.x[4].rgb * (select(exp(-(cd - cs) / (cs * 0.7)), 1.0, cd < cs) * 1.8);
  }
  col += tint * (exp(-r / (R * 0.03)) * 0.6); // the centre
  return col;
}
// the trace's glow and the beam's head at distance d from a line, s along the path
fn trace(d: f32, s: f32) -> vec2f {
  let L = u.x[2].y;
  let age = modp(u.x[2].x - s, L) / (L / SCOPE_PERIOD);
  let f = lineF(d);
  return vec2f(f * (0.14 + exp(-age / 0.5) * 0.95), f * exp(-age / 0.04) * 1.2);
}
fn scopeL(P: vec2f) -> vec3f {
  let C = u.x[0].xy;
  let R = u.x[0].z;
  let dv = P - C;
  let r = length(dv);
  var g = vec2f(0.0); // glow, head
  // the face: the circle, from 12 o'clock clockwise
  if (abs(r - R) <= 0.06) {
    g += trace(abs(r - R), modp(atan2(dv.y, dv.x) + 1.5707963, TAU) * R);
  }
  var s0 = TAU * R;
  // the 12 marks, outward
  for (var k = 0; k < 12; k++) {
    let a = f32(k) / 12.0 * TAU - 1.5707963;
    let dir = vec2f(cos(a), sin(a));
    let q = seg(P, C + dir * R * 0.86, C + dir * R * 0.97);
    if (q.x <= 0.06) { g += trace(q.x, s0 + q.y * 0.11 * R); }
    s0 += 0.11 * R;
  }
  // the hands, from the middle out
  let hands = array<vec2f, 3>(vec2f(u.x[1].y, 0.5), vec2f(u.x[1].z, 0.8), vec2f(u.x[1].w, 0.92));
  for (var k = 0; k < 3; k++) {
    let a = hands[k].x;
    let len = hands[k].y;
    let q = seg(P, C, C + vec2f(cos(a), sin(a)) * R * len);
    if (q.x <= 0.06) { g += trace(q.x, s0 + q.y * len * R); }
    s0 += len * R;
  }
  return (u.x[3].rgb + u.x[4].rgb) * g.x + vec3f(1.0) * g.y;
}
fn sampleCell(P: vec2f, c: vec2i) -> vec4f {
  var col = vec3f(0.0);
  if (u.x[0].w < 0.5) { col = radarL(P); } else { col = scopeL(P); }
  return vec4f(u.x[6].rgb + col * (1.0 + u.x[2].z), 1.0);
}
