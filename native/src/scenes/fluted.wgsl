// Fluted glass: a wall of ribbed glass with long soft bands of light drifting behind it.
// Every rib is a lens standing on end: it shows a strip of what is behind it, turned left
// to right and squeezed, so a band shows in it as a long leaning blade that tapers where
// it leaves the rib. The outermost column of a rib bends light far more than the rest: a
// thin line of light from much further off, carrying on into the dark.
// p0..p2: a band's middle (x, y, screen heights), half its width, half its length;
// p3..p5: the cos and sin of its lean, how far behind the glass it is (in ribs), its strength;
// p6: cells to a rib, the ripple's reach (a share of half a band's width), where its two waves are.
// at: an app's round light: x, y, its radius, how far behind the glass; c: its hue, strength.
// HUE0, HUE1, HUE2 (put in front of this file by sheen.rs): the bands' hues.

// What one cell shows of band i. xc: the middle of the cell's rib; bend: how far the lens
// moves this cell's view sideways for something one rib behind the glass; soft: how much
// of the band is soft edge
fn band(i: i32, hue: vec3f, soft: f32, xc: f32, y: f32, bend: f32, wav: f32, edge: bool) -> vec3f {
  let at = u.p[i];
  let b = u.p[i + 3];
  let far = b.z;
  // glass bends blue a little more than red, so a band's edges split into colours
  let qx = vec3f(xc + wav * far - at.x) - far * bend * vec3f(0.9, 1.0, 1.1);
  let qy = y - at.y;
  var across = qx * b.x + qy * b.y;
  let along = qy * b.x - qx * b.y;
  // a slow ripple runs along the band, a longer wave one way and a shorter one back: in
  // every rib the blade's tip rises and falls, each rib a little after its neighbour
  let fi = f32(i);
  across += u.p[6].y * at.z * (sin(along.y * 8.0 - u.p[6].z + fi * 2.0) + 0.3 * sin(along.y * 17.0 + u.p[6].w + fi));
  // 0 at the band's middle, 1 at its edge
  let d = sqrt(across * across / (at.z * at.z) + along * along / (at.w * at.w));
  var f: vec3f;
  if (edge) {
    f = 0.5 * exp(-d * d * 1.6); // the edge's line fades out slowly, far from the band
  } else {
    f = pow(1.0 - smoothstep(vec3f(1.0 - soft), vec3f(1.0), d), vec3f(1.4));
  }
  return (hue + 0.05) * b.w * f;
}

fn cellLight(P: vec2f, pix: vec2f, cc: vec2i) -> Cell {
  let cells = i32(u.p[6].x);
  let k = cc.x % cells; // which column of its rib this cell is: 0 is the groove
  let rib = cc.x / cells;
  let w = u.p[6].x * pix.x; // a rib's width, screen heights
  let uu = (f32(k) + 0.5) / u.p[6].x - 0.5; // across the rib: -0.5 .. 0.5
  let xc = (f32(rib) + 0.5) * w;
  // no two ribs are quite alike, and none is perfect: each wavers a little along its length
  let own = hash3(rib, 0, 61);
  let wav = 0.004 * sin(P.y * 6.0 + f32(rib) * 1.7) + 0.002 * sin(P.y * 17.0 - f32(rib) * 2.9);
  // the lens: it bends most near the rib's edges, and its outermost column far more than the rest
  let edge = k == 1 || k == cells - 1;
  var lens = uu + 1.5 * uu * uu * uu;
  if (edge) {
    lens = sign(uu) * 1.05;
  }
  let bend = w * lens * (0.88 + 0.24 * own);
  var o = band(0, HUE0, 0.6, xc, P.y, bend, wav, edge) + band(1, HUE1, 0.6, xc, P.y, bend, wav, edge) + band(2, HUE2, 0.7, xc, P.y, bend, wav, edge);
  // the apps' lights: the only round ones
  let n = i32(u.n);
  for (var i = 0; i < n; i++) {
    let far = u.at[i].w;
    let q = vec2f(xc + wav * far - far * bend - u.at[i].x, (P.y - u.at[i].y) / 1.1) / u.at[i].z;
    let r = length(q);
    var body = 0.5 * exp(-r * r * 1.4);
    var hides = body;
    if (!edge) {
      body = (1.0 - smoothstep(0.82, 1.0, r)) * (0.22 + 0.78 * pow(max(0.0, 1.0 - r * r), 1.2));
      hides = 1.0 - smoothstep(0.7, 1.0, r);
    }
    // an app's light is nearer the glass than the bands: it hides them, so its colour stays its own
    o *= 1.0 - 0.9 * min(1.0, u.c[i].a) * hides;
    o += (u.c[i].rgb + 0.1) * u.c[i].a * (body + 0.12 * exp(-r * r / 1.5));
  }
  // a rib passes most light down its middle, a thin line at its edge, and next to none in the groove
  var through = 0.07 + 0.93 * pow(max(0.0, cos(3.0 * (uu + 0.03))), 1.5);
  if (edge) {
    through = 0.5;
  }
  if (k == 0) {
    through = 0.03;
  }
  o *= through * (0.86 + 0.28 * own);
  // where the light is strong it burns white
  let m = max(o.r, max(o.g, o.b));
  o = mix(o, vec3f(m), 0.6 * smoothstep(0.9, 1.8, m));
  o *= 1.0 + 0.8 * u.flash;
  return Cell(o, vec2f(0.0, 1.0)); // every character a |
}

// ---- the look ----
const WASH = 0.5;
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
