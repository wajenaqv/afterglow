// The jellyfish's light (src/wallpapers/jellyfish-gl.js ACC_VS): every bell,
// arm and tentacle sample, and every speck of marine snow, is a point. This
// works out where it is, how bright and what colour, finds its character cell,
// and the point adds its light there (additive blending). A second target
// collects how much of a cell's light is tentacle.

struct J {
  cam: vec4f, // cos yaw, sin yaw, cos pitch, sin pitch
  view: vec4f, // W, H (CSS px), the camera's distance, its focal length
  grid: vec4f, // a cell's width and height (CSS px), columns, rows
  deep: vec4f, // the colour of distance (0..255), the clock
  snow: vec4f, // the snow's colour, half the visible width in world units
  steps: vec4f, // bell step, samples per unit of ring, line step, tentacles
  // one jelly
  c: vec4f, // its centre (x, y, z), how far it has faded in
  tilt: vec4f, // cos and sin of its tilt, the bell's radius and height now
  a: vec4f, // pulse, flash, excite, its size
  b: vec4f, // period, phase, push
  bell: vec4f,
  glow: vec4f,
  tent: vec4f,
};
@group(0) @binding(0) var<uniform> j: J;

struct V {
  @builtin(position) pos: vec4f,
  @location(0) col: vec4f,
  @location(1) tent: f32,
};

const PI = 3.141592653589793;
const TH_MAX = 1.3;
const PUSH = 0.35;

fn pulseF(tt: f32) -> f32 {
  let u = fract((tt + j.b.y) / j.b.x);
  if (u < 0.3) {
    return sin((u / 0.3) * (PI / 2.0));
  }
  let c = cos(((u - 0.3) / 0.7) * (PI / 2.0));
  return c * c;
}
fn pAt(tt: f32) -> f32 {
  return max(pulseF(tt), 0.75 * j.a.z);
}
fn pushOf(tt: f32) -> f32 {
  let c = (tt + j.b.y) / j.b.x;
  let f = min(1.0, (c - floor(c)) / 0.45);
  return floor(c) + f * f * (3.0 - 2.0 * f);
}
fn drag(lag: f32) -> f32 {
  return PUSH * (j.b.z - pushOf(j.deep.w - lag));
}

fn off() -> V {
  return V(vec4f(2.0, 2.0, 0.0, 1.0), vec4f(0.0), 0.0);
}

// project, find the cell, weight by area and fog
fn glow(p: vec3f, b: f32, col0: vec3f, isTent: f32, area: f32) -> V {
  var col = col0;
  let x1 = p.x * j.cam.x - p.z * j.cam.y;
  let z1 = p.x * j.cam.y + p.z * j.cam.x;
  let y2 = p.y * j.cam.z - z1 * j.cam.w;
  let z2 = p.y * j.cam.w + z1 * j.cam.z + j.view.z;
  if (z2 < 1.0) {
    return off();
  }
  let focal = j.view.w;
  let c = floor((j.view.x / 2.0 + (x1 * focal) / z2) / j.grid.x);
  let r = floor((j.view.y / 2.0 - (y2 * focal) / z2) / j.grid.y);
  if (c < 0.0 || r < 0.0 || c >= j.grid.z || r >= j.grid.w) {
    return off();
  }
  let cellArea = ((j.grid.x * z2) / focal) * ((j.grid.y * z2) / focal);
  // seen through water: farther away is dimmer and bluer
  let fog = clamp((z2 - (j.view.z - 4.0)) / 8.0, 0.0, 1.0);
  if (fog > 0.0) {
    col += (j.deep.rgb - col) * (fog * 0.45);
  }
  var w = b;
  if (area > 0.0) {
    w = (b * area) / cellArea;
  }
  w *= 1.0 - 0.45 * fog;
  // the middle of its cell (row 0 is the top row)
  let pos = vec4f((c + 0.5) / j.grid.z * 2.0 - 1.0, 1.0 - (r + 0.5) / j.grid.w * 2.0, 0.0, 1.0);
  return V(pos, vec4f(col / 255.0 * w, w), isTent * w);
}

@vertex
fn vs_point(@location(0) aP: vec4f, @location(1) aKind: f32) -> V {
  let kind = i32(aKind + 0.5);
  let t = j.deep.w;
  if (kind == 3) {
    // marine snow, drifting slowly down
    let m = aP.y - t * (0.08 + aP.w * 0.06) + 10.0;
    let y = m - 20.0 * floor(m / 20.0) - 10.0;
    return glow(vec3f(aP.x * j.snow.w * 1.05 + sin(t * 0.2 + aP.w * 9.0) * 0.3, y, aP.z), 0.06 + 0.1 * aP.w, j.snow.rgb, 0.0, 0.0);
  }
  let R = j.tilt.z;
  let Hb = j.tilt.w;
  let P = j.a.x;
  let flash = j.a.y;
  let jr = j.a.w;
  var local: vec3f;
  var b: f32;
  var col: vec3f;
  var isTent = 0.0;
  var area: f32;
  if (kind == 0) {
    // bell: ring th, sample i of the ring
    let th = aP.x;
    let i = aP.y;
    let sth = sin(th);
    let cth = cos(th);
    let ring = max(10.0, floor(sth * R * j.steps.y + 0.5));
    if (i >= ring) {
      return off();
    }
    let thf = th / TH_MAX;
    // the rim curls in as the bell contracts and flares out as it relaxes
    let edge = max(0.0, th - 1.02);
    let flare = 1.0 + edge * (0.45 * (1.0 - P) - 0.5 * P);
    let ny = cth * (R / Hb);
    let whiten = pow(thf, 5.0) * 0.4;
    let rim = j.bell.rgb + (vec3f(255.0) - j.bell.rgb) * whiten;
    let gr = abs(th - 0.5);
    let ph = (i / ring) * PI * 2.0;
    let cph = cos(ph);
    let sph = sin(ph);
    let scallop = 1.0 + 0.035 * sin(ph * 16.0) * thf;
    local = vec3f(R * sth * cph * scallop * flare, Hb * cth, R * sth * sph * scallop * flare);
    let nx = sth * cph;
    let nz = sth * sph;
    let nl = sqrt(nx * nx + ny * ny + nz * nz);
    let facing = abs((nx * j.cam.y - nz * j.cam.x) / nl); // how directly this bit of membrane faces us
    b = 0.02 + 0.22 * pow(max(0.0, 1.0 - facing), 2.2); // translucent: faint, edges glow
    b += 0.3 * pow(thf, 8.0);
    if (abs(sin(ph * 4.0)) < 0.07 && th > 0.25) {
      b += 0.18; // eight radial canals
    }
    // four horseshoe gonads round the top, glowing through the bell
    let gq = abs(sin(ph * 2.0));
    var gonad = 0.0;
    if (gr < 0.14 && gq > 0.6) {
      gonad = 1.0 - gr / 0.14;
    }
    b += gonad * 0.7;
    b *= flash;
    col = rim;
    if (gonad > 0.2) {
      col = j.glow.rgb;
    }
    area = j.steps.x * R * ((PI * 2.0) / j.steps.y);
  } else if (kind == 1) {
    // oral arm a, s units down, u across
    let a = aP.x;
    let s = aP.y;
    let u = aP.z;
    let armLen = aP.w;
    let ang = a * (PI / 2.0) + 0.4;
    let ca = cos(ang);
    let sa = sin(ang);
    let sway = sin(s * 1.6 - t * 1.1 + a) * 0.15 * s;
    let ruffle = sin(s * 9.0 + u * 3.0 - t * 2.0) * 0.08;
    let w = u * 0.12 * jr * (1.0 - s / (1.2 * armLen));
    local = vec3f(ca * (0.12 + sway) - sa * w + ruffle * ca, Hb * 0.15 - s - drag(s * 0.08) * 0.6, sa * (0.12 + sway) + ca * w + ruffle * sa);
    b = 0.14 * flash * (1.0 - (s / armLen) * 0.6);
    col = j.glow.rgb + (j.bell.rgb - j.glow.rgb) * 0.5;
    area = j.steps.z * 0.07 * jr;
  } else {
    // tentacle i, s units down, len long
    let i = aP.x;
    let s = aP.y;
    let len = aP.z;
    let ph = (i / j.steps.w) * PI * 2.0;
    let rx = R * sin(TH_MAX) * cos(ph);
    let rz = R * sin(TH_MAX) * sin(ph);
    let ry = Hb * cos(TH_MAX);
    // waves travel down each tentacle, growing towards the tip
    let k = s / len;
    let wave1 = sin(s * 1.1 - t * 1.5 + i * 1.7) * 0.35 * k;
    let wave2 = cos(s * 0.8 - t * 1.1 + i) * 0.25 * k;
    // lower down, it follows the bell's width and push from a moment ago
    let lag = s * 0.11;
    let pl = pAt(t - lag);
    let follow = (1.0 - 0.18 * pl) / (1.0 - 0.18 * P);
    let spread = (1.0 + 0.05 * s * (1.0 - pl)) * follow;
    local = vec3f(rx * spread + wave1, ry - s - drag(lag) * 0.7, rz * spread + wave2);
    b = 1.1 * (1.0 - k * 0.85);
    col = j.tent.rgb;
    isTent = 1.0;
    area = j.steps.z * 0.05;
  }
  // local -> world: the jelly's small tilt
  let world = vec3f(j.c.x + local.x * j.tilt.x - local.y * j.tilt.y, j.c.y + local.x * j.tilt.y + local.y * j.tilt.x, j.c.z + local.z);
  return glow(world, b * j.c.w, col, isTent, area);
}

struct Lit {
  @location(0) light: vec4f,
  @location(1) tent: vec4f,
};
@fragment
fn fs_point(v: V) -> Lit {
  return Lit(v.col, vec4f(v.tent, 0.0, 0.0, 0.0));
}
