// Satin (src/wallpapers/satin.js). p0: across the folds (xy); p1 line, p2 highlight, p3 shade colours.
// at: x, y, kind (0 a patch, 1 a sweep), where the sweep is
fn fbm3(x: f32, y: f32) -> f32 {
  return 0.57 * vn(x, y, 3) + 0.29 * vn(2.03 * x + 17.1, 2.03 * y + 3.7, 4) + 0.14 * vn(4.1 * x - 7.3, 4.1 * y + 11.9, 5);
}
// the folds' phase at (x, y), and the warp there
fn fold(x: f32, y: f32) -> vec3f {
  let wx = fbm3(0.9 * x + u.t * 0.01, 0.9 * y);
  let wy = fbm3(0.9 * x + 7.7, 0.9 * y - u.t * 0.008);
  let ph = TAU * (3.0 * (x * u.p[0].x + y * u.p[0].y + 0.9 * wx) + 0.7 * wy) + sin(u.t * 0.12 + y * 2.0) * 0.6;
  return vec3f(ph, wx, wy);
}
fn cellLight(P: vec2f, pix: vec2f, cc: vec2i) -> Cell {
  let f = fold(P.x, P.y);
  let ph = f.x;
  let w = f.yz;
  let gx = fold(P.x + pix.x, P.y).x - ph;
  let gy = fold(P.x, P.y + pix.y).x - ph;
  let region = smoothstep(0.3, 0.5, fbm3(0.7 * P.x + 2.0 * w.x + 3.1, 0.7 * P.y + 2.0 * w.y - 1.7));
  let diffuse = 0.5 + 0.5 * sin(ph);
  let spec = pow(max(0.0, cos(ph - 0.75)), 6.0);
  let thread = 0.5 + 0.5 * cos(ph * 6.0 + 9.0 * w.y);
  let fine = pow(thread, 4.0) * (0.3 + 0.7 * diffuse);
  let streak = pow(thread, 12.0) * spec;
  let L = (region * (0.32 * diffuse + 0.8 * spec) * (0.8 + 0.35 * fine) + 0.25 * streak) * (1.0 + 0.8 * u.flash);
  let hollow = (1.0 - region) * (0.35 + 0.65 * diffuse) * 0.9;
  var o = mix(u.p[1].rgb, u.p[2].rgb, clamp((L - 0.6) * 1.2, 0.0, 1.0)) * L + u.p[3].rgb * hollow;
  let n = i32(u.n);
  for (var i = 0; i < n; i++) {
    var m: f32;
    if (u.at[i].z < 0.5) {
      let dd = P - u.at[i].xy;
      m = exp(-dot(dd, dd) / 0.02);
    } else {
      let s = (P.x * 0.83 - P.y * 0.55 - u.at[i].w) / 0.12;
      m = exp(-s * s);
    }
    m *= u.c[i].a * (0.25 + spec);
    o += (u.c[i].rgb * (0.3 + 1.1 * L) - o) * min(1.0, m) + u.c[i].rgb * 0.1 * m;
  }
  return Cell(o, vec2f(-gy / pix.y, gx / pix.x));
}

// ---- the look (satin.js `look`) ----
const WASH = 0.28;
const WEXP = 2.0;
const WPOW = 1.5;
const LIFT = 0.7;
const T0 = 0.01;
const GAIN = 5.0;
const BASE = 2.2;
const WHITE = 0.6;
const DICE = 0.4;
const JSCALE = 1.0;
const EQ = 1;
const BY_TONE = false;
const NR = 6.0;

