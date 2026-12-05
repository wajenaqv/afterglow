// Planet (src/wallpapers/planet.js). Before this file come the look's
// constants from sheen.rs: LOOK (0 rim: a dark globe with a glowing edge,
// 1 lantern: it glows from inside, 2 crescent: lit from behind), RINGS,
// LIGHT (where the light comes from), AURA and RING (the glow's and the
// rings' strength).
// p0: centre x, y, size, specks per globe radius; p1: cos, sin of the globe's
// turn, the rings' clock; p2: a message's tint (rgb, strength); p3, p4: the two
// colours; p5, p6, p7: the tilt matrix M's rows (planet space to the screen's).
// at: x, y, kind (0 a moon, 1 a message running out through the rings,
// 2 a ringlet, 3 a band), its radius or latitude; c: rgb, strength
const RR = 0.9; // the globe's radius
const ORBIT = 0.11; // the rings' dust at one globe radius, rad/s

fn cellLight(P: vec2f, pix: vec2f, cc: vec2i) -> Cell {
  let geo = u.p[0];
  let spin = u.p[1];
  let tint = u.p[2];
  let pa = u.p[3].rgb;
  let pb = u.p[4].rgb;
  // M's rows as columns: MT * v is M's transpose times v
  let MT = mat3x3f(u.p[5].xyz, u.p[6].xyz, u.p[7].xyz);
  let qx = (P.x - geo.x) / geo.z;
  let qy = (geo.y - P.y) / geo.z;
  let d2 = qx * qx + qy * qy;
  let GF = geo.w;
  let fl = 1.0 + 0.8 * u.flash;
  let ti = tint.a;
  let n = i32(u.n);
  var col = vec3f(0.0);
  if (d2 < RR * RR) {
    // the globe: the point of the sphere this cell sees
    let nn = vec3f(qx / RR, qy / RR, sqrt(1.0 - d2 / (RR * RR)));
    let lit = max(0.0, dot(nn, LIGHT));
    let l = MT * nn;
    let sx = l.x * spin.x + l.z * spin.y; // turned back to where this point was at the start
    let sz = l.z * spin.x - l.x * spin.y;
    let bn = 0.5 * (vn(2.0 * sx + 7.0, 5.0 * l.y + 3.0, 3) + vn(2.0 * sz + 3.0, 5.0 * l.y + 9.0, 4));
    let lat = asin(clamp(l.y, -1.0, 1.0));
    let band = 0.5 + 0.5 * sin(lat * 9.0 + 3.2 * bn);
    let g1 = 0.5 * (vn(sx * GF + 31.0, l.y * GF, 5) + vn(sz * GF + 11.0, l.y * GF + 5.0, 6));
    let gr = 0.3 + 3.6 * g1 * g1; // the specks
    var f = 0.045 + 0.12 * lit * (0.6 + 0.4 * band) + 1.9 * pow(1.0 - nn.z, 3.2) * (0.42 + 0.58 * pow(lit, 0.6));
    if (LOOK == 1) {
      f = (0.08 + 0.62 * pow(nn.z, 1.6)) * (0.62 + 0.38 * band) + 0.26 * pow(1.0 - nn.z, 4.0);
    } else if (LOOK == 2) {
      f = 0.015 + 1.5 * pow(lit, 0.75) * (0.7 + 0.3 * band) + 0.3 * pow(1.0 - nn.z, 5.0) * smoothstep(-0.5, 0.3, nn.x * LIGHT.x + nn.y * LIGHT.y);
    }
    let q = clamp(0.5 - 0.5 * nn.y + 0.12 * (band - 0.5), 0.0, 1.0);
    let ta = 0.25 * ti;
    col = mix(mix(pa, pb, q), tint.rgb, ta) * (f * gr * fl * (1.0 + ta));
    for (var i = 0; i < n; i++) {
      if (u.at[i].z < 2.5) {
        continue;
      }
      let s = (lat - u.at[i].w) / 0.08;
      let p = exp(-s * s);
      col = col * (1.0 - 0.85 * p * min(1.0, u.c[i].a)) + u.c[i].rgb * (0.8 * p * u.c[i].a * gr * fl * (0.45 + 0.55 * nn.z));
    }
  } else if (d2 < 2.25 * RR * RR) {
    // the glow just outside the globe, stronger towards the light
    let d = sqrt(d2) / RR;
    let lit = max(0.0, (qx * LIGHT.x + qy * LIGHT.y) / (d * RR));
    let ta = min(1.0, 1.6 * ti);
    let w = AURA * 1.1 * exp(-(d - 1.0) / 0.06) * (0.25 + 0.75 * pow(lit, 0.7)) * (0.4 + 1.2 * hash3(cc.x, cc.y, 12)) * fl * (1.0 + ta);
    col = mix(pa, tint.rgb, ta) * w;
  }
  if (RINGS && d2 < 5.76 * RR * RR) {
    // the rings: where this cell's ray crosses their plane
    let z = -(MT[0].y * qx + MT[1].y * qy) / MT[2].y;
    let l = MT * vec3f(qx, qy, z);
    let rr = length(l.xz) / RR;
    if (rr > 1.24 && rr < 2.34 && !(z < 0.0 && d2 < 0.97 * RR * RR)) {
      let pf = (0.25 * smoothstep(1.26, 1.3, rr) + 0.75 * smoothstep(1.48, 1.52, rr) - 0.97 * smoothstep(1.93, 1.96, rr) + 0.57 * smoothstep(2.01, 2.04, rr) - 0.6 * smoothstep(2.27, 2.32, rr)) * (0.78 + 0.22 * sin(rr * 60.0));
      let dl = qx * LIGHT.x + qy * LIGHT.y + z * LIGHT.z;
      let off = d2 + z * z - dl * dl;
      var sh = 1.0; // the globe's shadow
      if (dl < 0.0) {
        sh = 0.06 + 0.94 * smoothstep(0.9 * RR * RR, 1.06 * RR * RR, off);
      }
      let lane = floor(rr * GF * 0.6);
      let an = atan2(l.z, l.x) - ORBIT * pow((lane + 0.5) / (GF * 0.6), -1.5) * spin.z;
      let fa = rr * GF * 0.45;
      let g1 = vn(fa * cos(an) + 40.0, fa * sin(an) + 40.0, 20 + i32(lane));
      let gr = 0.3 + 2.6 * g1 * g1;
      var w = RING * pf * sh * gr * fl;
      var rc = mix(pb, pa, smoothstep(1.28, 2.3, rr));
      for (var i = 0; i < n; i++) {
        let k = u.at[i].z;
        if (k < 0.5 || k > 2.5) {
          continue;
        }
        if (k < 1.5) {
          let s = (rr - u.at[i].w) / 0.11;
          let p = exp(-s * s);
          rc = mix(rc, u.c[i].rgb, p);
          w *= 1.0 + 1.6 * p;
        } else {
          // a waiting app's ringlet: one lane in its colour
          let s = (rr - u.at[i].w) / 0.045;
          let p = exp(-s * s) * min(1.0, u.c[i].a);
          rc = mix(rc, u.c[i].rgb, p);
          w += (1.25 * sh * gr * fl * u.c[i].a - w) * p;
        }
      }
      col += rc * w;
    }
  }
  for (var i = 0; i < n; i++) {
    if (u.at[i].z > 0.5) {
      continue;
    }
    let dd = P - u.at[i].xy;
    col += u.c[i].rgb * (1.3 * u.c[i].a * exp(-dot(dd, dd) / 0.00022) * (0.6 + 0.8 * hash3(cc.x, cc.y, 13)));
  }
  if (col.r + col.g + col.b < 0.01 && hash3(cc.x, cc.y, 900) < 0.004) {
    // a star
    let h1 = hash3(cc.x, cc.y, 901);
    let s = (0.1 + 0.22 * h1 * h1) * (0.75 + 0.25 * sin(u.t * 0.4 + hash3(cc.x, cc.y, 902) * TAU)) * fl;
    col = vec3f(s, s, s * 1.05);
  }
  return Cell(col, vec2f(0.0));
}

// ---- the look: characters by brightness ----
const WASH = 0.4;
const WEXP = 1.5;
const WPOW = 1.0;
const LIFT = 0.0;
const T0 = 0.0;
const GAIN = 0.0;
const BASE = 1.0;
const WHITE = 0.6;
const DICE = 0.2;
const JSCALE = 1.0;
const EQ = 1;
const BY_TONE = true;
const NR = 9.0;
