// The galaxy's stars (after points.wgsl and lumen_points.wgsl). Every star keeps
// its own distance from the middle and goes round, faster further in; the arms,
// their dust and clusters are a pattern that turns slowly, lighting stars as they
// pass through. galaxy/cpu.rs does the same on the CPU: keep the two in step.
// x[1] the clock, the galaxy's size, a star's gain, the flash
// x[2] its middle (screen heights), how many marks, how far the pattern has turned
// x[3..7] the core's colour, the warm light round it, the arms', their far ends', the clusters'
// from x[8], two to a mark: its place, reach and kind; its colour and strength
//   kind 0, a waiting app's stretch of an arm: its place along the winding, its angle, its length
//   kind 1, a message running outwards: reach is how far it has come

fn turned(p: vec2f, a: f32) -> vec2f {
  return vec2f(p.x * cos(a) - p.y * sin(a), p.x * sin(a) + p.y * cos(a));
}
// from the galaxy's plane to the screen
fn seen(p: vec3f) -> vec2f {
  let near = 1.0 + NEAR * (p.y * sin(TILT) + p.z * cos(TILT));
  return pu.x[2].xy + pu.x[1].y * near * turned(vec2f(p.x, p.y * cos(TILT) - p.z * sin(TILT)), ROLL);
}
// how much a place in the pattern shines (x), and how much its dust lets through (y).
// `an`: its angle, the pattern's turning taken off
fn disc(r: f32, an: f32) -> vec2f {
  let w = an + WIND * log(r + 0.03);
  // across the arms: 0 on one, growing outwards to 1 at the next; not quite even
  let x = fract(w / PI + 0.1 * (lump(vec3f(r * 7.0 * cos(an) + 30.0, r * 7.0 * sin(an) + 30.0, 33.0)) - 0.5));
  // filaments: noise drawn out along the arms, wide and fine
  let a = lump(vec3f(cos(w) * 5.0, sin(w) * 5.0, log(r + 0.03) * 2.1) + 20.0);
  let b = lump(vec3f(cos(w) * 15.0, sin(w) * 15.0, log(r + 0.03) * 6.3) + 20.0);
  let wide = 0.55 + 0.45 * smoothstep(0.1, 0.5, r); // the arms broaden outwards
  let ridge = exp(-x / (0.13 * wide + 0.05)) * smoothstep(0.0, 0.02, x) + 0.9 * exp(-(1.0 - x) / 0.018);
  let feather = smoothstep(0.42, 0.78, a) * exp(-x / 0.42);
  let light = ridge * (0.35 + 1.5 * b * b + 0.5 * a) + 0.5 * feather * (0.3 + b) + 0.035 + 0.3 * exp(-r / 0.07);
  // dust on the arms' inner edges, and in patches
  let d = (x - 0.9) / 0.05;
  var dust = exp(-d * d) * (0.55 + 0.6 * b) * smoothstep(0.3, 0.9, 1.2 - r) * smoothstep(0.07, 0.2, r);
  dust = max(dust, 0.8 * smoothstep(0.03, 0.12, r) * smoothstep(0.55, 0.75, b) * (1.0 - smoothstep(0.05, 0.35, x)));
  return vec2f(light, 1.0 - 0.92 * clamp(dust, 0.0, 1.0));
}

@vertex
fn vs_point(@builtin(vertex_index) vi: u32) -> PV {
  let i = i32(vi);
  let t = pu.x[1].x;
  let turn = pu.x[2].w;
  let a = hash3(i, 1, 0);
  let b = hash3(i, 2, 0);
  let c = hash3(i, 3, 0);
  let core = pu.x[3].rgb;
  let warm = pu.x[4].rgb;
  let far = pu.x[6].rgb;
  var p: vec3f;
  var col: vec3f;
  var e: f32;
  var r: f32;
  var angle = 0.0;
  let kind = i % 16;
  if (kind < 2) { // the core: a short soft bar, turning with the arms
    r = 0.34 * pow(a, 1.25);
    let h = 2.0 * b - 1.0;
    let s = sqrt(1.0 - h * h);
    let an = TAU * c + t * 0.12;
    p = r * vec3f(1.35 * s * cos(an), 0.72 * s * sin(an), 0.42 * h);
    p = vec3f(turned(p.xy, 2.35 + turn), p.z);
    col = mix(core, warm, smoothstep(0.02, 0.17, r));
    e = (0.42 * exp(-r / 0.035) + 0.3 * exp(-r / 0.095)) * (0.5 + c);
    if (p.z < 0.0) { // the half behind the disc shows through its dust
      let q = vec2f(p.x, p.y - p.z * tan(TILT));
      e *= 0.85 * mix(0.3, 1.0, disc(length(q), atan2(q.y, q.x) - turn).y);
    }
  } else if (kind == 2) { // clusters of new stars, strung along the arms like beads
    let k = i / 16 % 150;
    let big = hash3(k, 12, 0);
    r = 0.17 + 0.8 * pow(hash3(k, 11, 0), 0.8);
    let an = (f32(k % 2) + 0.045 + 0.05 * (hash3(k, 13, 0) - 0.5)) * PI - WIND * log(r + 0.03) + turn;
    angle = an;
    p = vec3f(r * cos(an), r * sin(an), 0.0) + (0.006 + 0.012 * big * big) * vec3f(gauss(i, 4), gauss(i, 5), 0.5 * gauss(i, 6));
    col = select(mix(far, vec3f(1.0), 0.45), pu.x[7].rgb, hash3(k, 14, 0) < 0.45);
    e = (0.25 + 1.3 * big * big) * (1.0 - smoothstep(0.7, 1.0, r)) * (0.8 + 0.2 * sin(t * 0.5 + f32(k)));
  } else { // the disc
    r = 0.04 - 0.36 * log(1.0 - 0.955 * a);
    let an = TAU * b + t * 0.05 / (0.22 + r);
    angle = an;
    p = vec3f(r * cos(an), r * sin(an), 0.014 * gauss(i, 4));
    let d = disc(r, an - turn);
    col = mix(pu.x[5].rgb, far, smoothstep(0.35, 0.85, r));
    col = mix(col, warm, 0.9 * (1.0 - smoothstep(0.05, 0.34, r)));
    col = mix(col, core, 0.6 * (1.0 - smoothstep(0.03, 0.16, r)));
    var mag = 0.45 + 2.2 * c * c * c * c; // a few stars far brighter than the rest
    if (hash3(i, 7, 0) < 0.006) {
      mag = 7.0 * (0.6 + 0.4 * sin(t * (0.7 + b) + a * 40.0));
      col = mix(col, vec3f(1.0), 0.6);
    }
    e = 1.25 * d.x * d.y * mag * (0.2 + 0.8 * smoothstep(0.04, 0.3, r) + 1.1 * smoothstep(0.4, 0.75, r)) * (1.0 - smoothstep(0.85, 1.2, r));
  }
  let at = seen(p);
  for (var n = 0; n < i32(pu.x[2].z); n++) {
    let m = pu.x[8 + 2 * n];
    let hue = pu.x[9 + 2 * n];
    var k = 0.0;
    var more = 1.0;
    if (m.w > 0.5) {
      let d = m.z - r;
      k = smoothstep(-0.05, 0.06, d) * exp(-max(d, 0.0) / 0.4);
    } else if (kind >= 2) { // the arm's own stars take the app's colour, along the arm and a little across it
      var along = angle - m.y;
      along -= TAU * round(along / TAU);
      let over = (along + WIND * log(r + 0.03) - m.x - 0.2) / (0.2 + 0.6 * m.z);
      along /= m.z;
      k = exp(-along * along - over * over);
      more = 0.7;
    }
    k = min(1.0, k * hue.w);
    col = mix(col, hue.rgb, min(1.0, 1.3 * k));
    e *= 1.0 + more * k;
  }
  return PV(cellPos(at), col * e * pu.x[1].z * (1.0 + 0.9 * pu.x[1].w));
}
