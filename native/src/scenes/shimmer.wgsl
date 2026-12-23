// Shimmer (src/wallpapers/shimmer.js LIGHT_FS): sunlight glittering on open water.
// x[0..3] the waves' phases; x[3] the glint's colour, water on; x[4] the water's
// colour; x[5] the sun; x[6..9] gusts (rgb, age; < 0: none); x[9] their linger;
// x[10..18] waiting apps: the middle of their patch on the water (x, z);
// x[18..26] their colour, how lit (0: none)
const TOL2 = 0.002116; // the sun's size, as a slope, squared
const GUST_S = 5.0;
const POINT = 2.4;

@fragment
fn fs_light(@builtin(position) pos: vec4f) -> LightOut {
  let c = vec2i(pos.xy);
  // gusts: bands of ruffled water crossing from far to near, in the app's colour
  // (they need the water's place before its waves: the same ray as water())
  var p0 = ((vec2f(c) + 0.5) * u.cell - 0.5 * u.res) / viewH();
  p0.y = -p0.y;
  let dir0 = normalize(vec3f(p0.x * FOV, -0.7071 + p0.y * FOV * 0.7071, 0.7071 + p0.y * FOV * 0.7071));
  let w0 = dir0.xz * (CAMH / -dir0.y);
  var band = 0.0;
  var gcol = u.x[3].rgb;
  for (var j = 0; j < 3; j++) {
    let age = u.x[6 + j].a;
    if (age < 0.0) {
      continue;
    }
    let zF = 17.0 - 16.0 * age / GUST_S;
    let patchy = 0.55 + 0.45 * sin(w0.x * 0.9 + sin(w0.y * 0.7) * 1.5 + 2.0);
    let e = (w0.y - zF) / 1.3;
    let b = exp(-e * e) * patchy * smoothstep(0.0, 0.5, age);
    band = max(band, b);
    gcol = mix(gcol, u.x[6 + j].rgb, clamp(b * 1.6 + u.x[9][j], 0.0, 1.0));
  }
  let W = water(c, 1.0 + 0.9 * band);
  let dir = W.dir;
  let tH = W.tH;
  let w = W.w;
  let g = W.g;
  let vr = W.vr;
  let px = W.px;
  let h = normalize(u.x[5].xyz - dir);
  let dd = g + h.xz / h.y;
  let d2 = dot(dd, dd);
  let far = smoothstep(9.0, 13.5, tH);
  let t2 = TOL2 + vr;
  let th = TOL2 * 7.0 + vr;
  var glint = 3.2 * (0.1 + 0.9 * far) * (TOL2 / t2) * exp(-d2 / (2.0 * t2)) + 0.45 * (0.55 + 0.45 * far) * (TOL2 * 7.0 / th) * exp(-d2 / (2.0 * th));
  let sheen = exp(-d2 / (2.0 * (0.03 + vr)));
  let wat = pow(clamp(0.5 + 1.7 * (g.x * 0.25 - g.y), 0.0, 1.0), 2.2) * (0.4 + 0.4 * smoothstep(3.0, 14.0, tH)) + 0.9 * sheen;
  // the cell's point of glitter: a facet with a tilt of its own
  let ma = 6.2831853 * hash3(c.x, c.y, 1) + u.t * (0.1 + 0.25 * hash3(c.x, c.y, 3));
  let mr = 0.06 * sqrt(-2.0 * log(max(1e-4, hash3(c.x, c.y, 2)))) * select(1.0, 2.6, hash3(c.x, c.y, 5) > 0.8);
  let sd = dd + mr * vec2f(cos(ma), sin(ma));
  let s0 = 0.001 * (2.0 - far);
  let ts = s0 + vr * 0.5;
  let hb = hash3(c.x, c.y, 4);
  var s = smoothstep(0.2, 0.9, (s0 / ts) * exp(-dot(sd, sd) / (2.0 * ts))) * (0.45 + 1.55 * hb * hb);
  glint *= 1.0 + 1.2 * u.flash;
  s *= 1.0 + 0.8 * u.flash;
  // waiting apps: each turns a patch of the sun's glitter its colour
  var m = 0.0;
  var wsum = 0.0;
  var lc = vec3f(0.0);
  var white = 1.0;
  for (var j = 0; j < 8; j++) {
    let e = (w - u.x[10 + j].xy) / PATCH;
    let d = dot(e, e);
    let a = exp(-d * d) * u.x[18 + j].a;
    m = max(m, a);
    wsum += a * a; // squared, so where two patches meet each keeps its own side
    lc += u.x[18 + j].rgb * a * a;
  }
  var lh = vec3f(0.0);
  if (m > 0.01) {
    let col = lc / wsum;
    // a message or an echo brightens the glitter there
    let up = 1.0 + 0.9 * max(m - 1.0, 0.0);
    glint *= up;
    s *= up;
    // a few faint sparkles of its own, for when the sun's glitter has wandered off
    let fd = vec2f(g.x, g.y + 0.03) + 0.9 * mr * vec2f(cos(ma), sin(ma));
    let own = OWN * smoothstep(0.25, 0.9, exp(-dot(fd, fd) / 0.02)) * smoothstep(0.55, 1.0, hb);
    s += own * m * (1.0 - clamp(glint + 2.0 * s, 0.0, 1.0));
    let tint = smoothstep(0.05, 0.6, m);
    gcol = mix(gcol, col, tint);
    white = 1.0 - PURE * tint; // the sun's sparkles are white-hot, an app's keep its colour
    lh = col * 0.025 * min(m, 1.6);
  }
  let sun = glint + POINT * s;
  var out: LightOut;
  out.o0 = vec4f(sun, s, far, 1.0);
  out.o1 = vec4f(u.x[4].rgb * (0.04 + 0.34 * wat) * u.x[3].a + gcol * 0.16 * min(glint, 2.6) + lh, 1.0);
  out.o2 = vec4f(gcol, white);
  return out;
}
