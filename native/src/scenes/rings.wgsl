// Rings: four overlapping rings in a row on black, drawn in small strokes lying along
// each line over a soft wash of their colour, with a glow round every line that thins
// into specks. A leaning band of light passes slowly over them from left to right.
// p0: the rings' radius (to the middle of the line), half the line's width, how far the
//     glow reaches, the rings' height (screen heights);
// p1: where the mark starts, how wide it is, where the passing band is, the line's soft edge;
// p2: the rings' centres (x); p3: each ring's brightness;
// p4..p7: the colour each ring is held in by a waiting app, and how much of it.
// at: a message: seconds since it came, its afterglow; c: its colour.
// INK and HOT (put in front of this file by sheen.rs): the rings' colour and what it
// burns towards under the passing light.

fn cellLight(P: vec2f, pix: vec2f, cc: vec2i) -> Cell {
  let shape = u.p[0];
  // the nearest ring's line
  var best = 1e9;
  var j = 0;
  var v = vec2f(1.0, 0.0);
  for (var i = 0; i < 4; i++) {
    let q = P - vec2f(u.p[2][i], shape.w);
    let d = abs(length(q) - shape.x);
    if (d < best) {
      best = d;
      j = i;
      v = q;
    }
  }
  let soft = u.p[1].w;
  let line = 1.0 - smoothstep(shape.y - soft, shape.y + soft, best);
  var glow = 0.0;
  if (shape.z > 0.0) {
    glow = exp(-max(0.0, best - shape.y) / shape.z);
  }
  let light = line + 0.45 * glow * (1.0 - line);
  // the passing band, leaning
  let along = P.x - u.p[1].x;
  let dy = P.y - shape.w;
  let b = (along - u.p[1].z - 0.55 * dy) / 0.11;
  var k = u.p[3][j] + 0.4 * exp(-b * b);
  // messages: a wash of the app's colour from left to right, a brighter edge in front
  var wc = vec3f(0.0);
  var wash = 0.0;
  var edge = 0.0;
  let n = i32(u.n);
  for (var m = 0; m < n; m++) {
    let here = max(0.0, u.at[m].x - along / u.p[1].y * 1.4 - 0.2 * dy);
    let a = clamp(here / 0.5, 0.0, 1.0) * exp(-pow(here / u.at[m].y, 1.5));
    wc += u.c[m].rgb * a;
    wash += a;
    let e = (here - 0.25) / 0.2;
    edge += exp(-e * e);
  }
  k += 0.3 * min(1.0, wash) + 0.3 * min(1.0, edge);
  k *= 1.0 + 0.6 * u.flash;
  let held = u.p[4 + j];
  var c = mix(INK, held.rgb, held.a);
  if (wash > 0.001) {
    c = mix(c, wc / wash, min(0.9, wash) * select(1.0, 0.35, held.a > 0.0));
  }
  // lit above rest (the band passing, a reaction), the middle of the line burns towards white
  let mid = clamp(1.0 - best / shape.y, 0.0, 1.0);
  c = mix(c, HOT, 0.5 * line * mid * mid * clamp(k - 1.0, 0.0, 1.0));
  // the strokes lie along the ring
  return Cell(c * k * light, vec2f(-v.y, v.x));
}

// ---- the look: fluted glass's, with a fainter wash ----
const WASH = 0.4;
const WEXP = 1.5;
const WPOW = 1.25; // (a power the CPU version works out with two square roots)
const LIFT = 0.7;
const T0 = 0.01;
const GAIN = 5.0;
const BASE = 2.0;
const WHITE = 0.1;
const DICE = 0.3;
const JSCALE = 1.0;
const EQ = 1;
const BY_TONE = false;
const NR = 6.0;
