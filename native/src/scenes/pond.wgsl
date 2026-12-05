// Pond (src/wallpapers/pond.js LIGHT_FS): rain on still water under an overcast sky.
// x[0..3] the waves' phases; x[3] the light's colour, water on; x[4] the water's
// colour; x[10..18] waiting apps' spots: on the water (x, z), on the screen (CSS
// px); x[18..26] their colour, how strong the tint; x[26..66] a ring: its middle
// on the water (x, z), how far out it is, how wide; x[66..106] its colour, 1 = a
// message's; x[106..146] where it landed (CSS px), how strong the ring is now,
// the landing's spark
const F0 = 0.03;
const SKY = 4.0;
const LIFT = 1.2;
const GAIN = 2.4;
const RING_L = 0.62;
const RING_K = 10.134170; // TAU / RING_L
const POINT = 2.4;
const MAX_DROPS = 40;

// the overcast sky's soft brighter patches, by where a mirrored ray points
fn cloud(p: vec2f) -> f32 {
  return 0.6 + 0.4 * sin(p.x * 1.3 + 0.8 * sin(p.y * 0.9 + u.t * 0.01)) * sin(p.y * 1.1 + 1.0);
}

@fragment
fn fs_light(@builtin(position) pos: vec4f) -> LightOut {
  let c = vec2i(pos.xy);
  let W = water(c, 1.0);
  let dir = W.dir;
  let w = W.w;
  let px = W.px;
  var g = W.g;
  var vr = W.vr;
  var gcol = u.x[3].rgb; // the light's colour
  var wcol = u.x[4].rgb; // the water's
  // rain: each drop a short train of ripples running outwards, fading as it widens
  var splash = 0.0;
  var splashMsg = 0.0;
  var splashC = vec3f(1.0);
  let keep = 1.0 - smoothstep(0.25, 0.6, W.fw / RING_L);
  var csum = vec3f(0.0);
  var msum = 0.0;
  let nd = i32(u.n);
  for (var j = 0; j < nd; j++) {
    let d = u.x[26 + j];
    let dc = u.x[66 + j];
    let ds = u.x[106 + j];
    if (ds.z <= 0.0 && ds.w <= 0.0) {
      continue;
    }
    // the landing's spark, in the cell it lands in
    let r = px - ds.xy;
    if (ds.w > splash && abs(r.x) < u.cell.x * 0.5 && abs(r.y) < u.cell.y * 0.5) {
      splash = ds.w;
      splashMsg = dc.a;
      splashC = dc.rgb;
    }
    let v = w - d.xy;
    let rr = length(v) + 1e-4;
    if (abs(rr - d.z) > 3.0 * d.w) {
      continue; // not near its ring
    }
    let uu = (rr - d.z) / d.w;
    let env = exp(-uu * uu) * ds.z;
    g += v / rr * env * 0.6 * cos(RING_K * (rr - d.z)) * keep;
    vr += env * env * 0.09 * (1.0 - keep * keep);
    csum += dc.rgb * env * dc.a;
    msum += env * dc.a;
  }
  // a coloured ring (a message's, a waiting app's): its light is in the app's colour, and so,
  // more softly, is the water it lifts
  if (msum > 1e-4) {
    gcol = mix(gcol, csum / msum, clamp(msum * 5.0, 0.0, 1.0));
    wcol = mix(wcol, csum / msum, 0.5 * clamp(msum * 1.3, 0.0, 1.0));
  }
  // The light: how much sky this bit of water mirrors (more the flatter you see it), and how bright
  // the sky is where its mirrored ray points
  let nrm = normalize(vec3f(-g.x, 1.0, -g.y));
  let fr = F0 + (1.0 - F0) * pow(1.0 - clamp(dot(-dir, nrm), 0.0, 1.0), 3.0);
  let fr0 = F0 + (1.0 - F0) * pow(1.0 + dir.y, 3.0); // still water
  let rd = reflect(dir, nrm);
  let L = fr * cloud(rd.xz / max(rd.y, 0.15)) * SKY;
  let L0 = fr0 * cloud(dir.xz / max(-dir.y, 0.15)) * SKY;
  let hb = hash3(c.x, c.y, 4);
  let h5 = hash3(c.x, c.y, 5);
  var glint = max(L - LIFT * L0, 0.0) * GAIN * (0.7 + 0.6 * hash3(c.x, c.y, 9));
  let wat = L * 4.0;
  // a small spark only on the steepest fresh crests
  var s = smoothstep(0.8, 1.7, glint) * select(0.0, 0.3 + 1.2 * hb * hb, h5 > 0.55);
  // the landing's spark: white for rain, the app's colour for a message's drop
  if (splash > 0.0) {
    s = max(s, 1.5 * splash);
    gcol = mix(vec3f(1.0), splashC, splashMsg * 0.85);
  }
  glint *= 1.0 + 1.2 * u.flash;
  s *= 1.0 + 0.8 * u.flash;
  // waiting apps: a very faint tint of the app's colour in the water where its drops keep landing
  let far = smoothstep(9.0, 13.5, W.tH);
  var lh = vec3f(0.0);
  for (var j = 0; j < 8; j++) {
    let lit = u.x[18 + j].a;
    if (lit <= 0.0) {
      continue;
    }
    let r = px - u.x[10 + j].zw;
    let d = dot(r, r) / (u.cell.y * u.cell.y);
    if (d > 200.0) {
      continue;
    }
    lh += u.x[18 + j].rgb * (0.1 * exp(-d / 40.0) * lit);
  }
  let sky = glint + POINT * s;
  var out: LightOut;
  out.o0 = vec4f(sky, s, far, 1.0);
  out.o1 = vec4f(wcol * (0.04 + 0.34 * wat) * u.x[3].a + gcol * 0.16 * min(glint, 2.6) + lh, 1.0);
  out.o2 = vec4f(gcol, 1.0);
  return out;
}
