// Marble (src/wallpapers/marble.js): the default "sheen" look, or with LINES
// the hairline look (?look=lines). sheen.rs puts in front of this file LINES,
// a reaction's RW (reach across the bands, radians of phase), RB (base light)
// and RG (own glow), and the look's constants (see sheen.wgsl).
// p0.x: lines per screen height; p1 line, p2 highlight, p3 shade colours.
// at: x, y, the crest's phase, how far along the band; c: rgb, strength
const MS = 0.95; // the warp's scale (screen heights)

fn fbm2(x: f32, y: f32) -> f32 {
  return 0.84 * vnq(x, y, 1) + 0.16 * vnq(1.97 * x + 17.1, 1.97 * y + 3.7, 2);
}
fn fbm3(x: f32, y: f32) -> f32 {
  return 0.57 * vnq(x, y, 3) + 0.29 * vnq(2.03 * x + 17.1, 2.03 * y + 3.7, 4) + 0.14 * vnq(4.1 * x - 7.3, 4.1 * y + 11.9, 5);
}
// the bands' phase at (x, y), and the first warp there
fn phase(x: f32, y: f32) -> vec3f {
  let qx = fbm2(MS * x, MS * y + u.t * 0.012);
  let qy = fbm2(MS * x + 5.2 - u.t * 0.01, MS * y + 1.3);
  let r = fbm2(MS * x + 2.4 * qx + 1.7, MS * y + 2.4 * qy + 9.2 + u.t * 0.006);
  return vec3f(TAU * u.p[0].x * (0.62 * x + 0.3 * y + 1.6 * r), qx, qy);
}
fn cellLight(P: vec2f, pix: vec2f, cc: vec2i) -> Cell {
  let f = phase(P.x, P.y);
  let ph = f.x;
  let q = f.yz;
  let gx = phase(P.x + pix.x, P.y).x - ph;
  let gy = phase(P.x, P.y + pix.y).x - ph;
  let spacing = TAU / max(length(vec2f(gx, gy)), 1e-6); // cells between bands here
  let e = fbm3(1.15 * P.x + 2.2 * q.x + 4.1, 1.15 * P.y + 2.2 * q.y - 3.3 - u.t * 0.004);
  let res = smoothstep(1.3, 2.4, spacing); // 0 where the bands are too close to draw one by one
  let env = 0.1 + 0.9 * smoothstep(0.27, 0.52, e); // the pools
  var L: f32; // the light
  var k: f32; // how far towards the highlight colour
  var hollow = 0.0; // shade colour in the pools
  var rw: f32; // how strongly a reaction shows here
  if (LINES) {
    // every crest a hairline, with a soft shoulder each side so a line crossing cells fades from one to the next
    let crest = pow(smoothstep(0.3, 1.0, 0.5 + 0.5 * cos(ph)), 1.5);
    let line = res * crest + (1.0 - res) * 0.42;
    let sheen = 0.8 + 0.2 * sin(ph * 0.045 + u.t * 0.15);
    L = env * (0.15 + 1.15 * line) * sheen * (1.0 + 0.8 * u.flash);
    k = smoothstep(0.25, 1.15, L);
    hollow = (1.0 - env) * 0.1;
    rw = res * (0.3 + 0.7 * crest) + (1.0 - res) * 0.6;
  } else {
    let diffuse = 0.5 + 0.5 * sin(ph);
    let spec = pow(max(0.0, cos(ph - 0.75)), 6.0); // the narrow bright shoulder
    let thread = 0.5 + 0.5 * cos(ph * 5.0 + 9.0 * q.y);
    let fine = pow(thread, 4.0) * (0.3 + 0.7 * diffuse);
    let band = res * (0.5 * diffuse + 0.7 * spec) + (1.0 - res) * 0.45;
    L = env * (band * (0.8 + 0.35 * fine) + 0.25 * res * pow(thread, 12.0) * spec) * (1.0 + 0.8 * u.flash);
    k = smoothstep(0.35, 1.1, L);
    rw = 0.5 + spec;
  }
  var o = mix(u.p[1].rgb, u.p[2].rgb, k) * L + u.p[3].rgb * hollow;
  let n = i32(u.n);
  for (var i = 0; i < n; i++) {
    let d = ph - u.at[i].z;
    if (abs(d) > 2.0 * RW) {
      continue;
    }
    let dd = P - u.at[i].xy;
    let m = u.c[i].a * exp(-(d / RW) * (d / RW)) * exp(-dot(dd, dd) / (u.at[i].w * u.at[i].w)) * rw;
    o += (u.c[i].rgb * (RB + 1.2 * L) - o) * min(1.0, m) + u.c[i].rgb * RG * m;
  }
  return Cell(o, vec2f(-gy / pix.y, gx / pix.x));
}
