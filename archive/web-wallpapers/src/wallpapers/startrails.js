// Star trails: a long exposure of the night sky over mountain silhouettes.
// Every star turns slowly around the pole star; sixty leave a trail, brightest
// at the star and fading towards the oldest light. The other stars are
// characters, twinkling a little. Two ridges of mountains along the bottom,
// drawn in characters: a slope-following ridge line, shaded rock below, light
// haze over the horizon.
//
// Looks (?look=), all but the first version made of characters, with every
// star drawn at its true position so it turns smoothly on its trail's head:
//   glide (default): each trail is a chain of characters laid along its arc,
//     a character and a gap apart, the arc's direction picking `- \ | /`,
//     thinning into `.` specks at the tail. Nothing snaps to the grid, so
//     the whole sky turns smoothly.
//   cells: light added up per character cell, like the other wallpapers'
//     renderers: one stroke per row (steep) or column (flat) where the light
//     is brightest, `.` / `'` specks beside it, a level stretch sliding to
//     `_` before it steps down a row. The most ASCII; the strokes step from
//     cell to cell while the stars glide.
//   glow: glide over a faint hairline arc.
//   lines: the first version, hairline arcs dotted with `.`, stars snapped to
//     the grid (kept to compare).
//
// Drawing: one canvas 2D renderer (which the browser composites on the GPU),
// not a GPU and a CPU pair: an exception to the wallpaper rule, like the clock.
// The mountains and the sky's glow are drawn once per resize into a cached
// layer. Cost a frame at 2560x1440 (JS, ?debug): glide 2.0 ms, cells 3.6,
// glow 3.2, lines 1.7. Glide and cells draw no arcs, the canvas cache that
// made this the heaviest wallpaper in memory.
//
// Reactions: a new message lights one star's trail in the app's colour,
// which fades back over the afterglow; every app with something waiting is a
// star whose trail glows in its colour until you rest the cursor on the star;
// a flash brightens every trail.
//
// Options: ?look=glide|cells|glow|lines ?tint=natural|warm|cool|green|colour ?fps ?debug

import { params, num, seeded, hash, STILL, STILL_AT, HOVER, pointer, onReaction, seenLantern, fontReady, sendStill, paceFrames, echoOf, echoWhite, ECHO_LIGHT } from "./common.js";
import { STARTRAILS, STAR_COOL, STAR_HOT } from "./palettes.js";

const TAU = Math.PI * 2;
const reduced = !STILL && matchMedia("(prefers-reduced-motion: reduce)").matches;
const preview = params.has("preview");
const clamp01 = (v) => (v < 0 ? 0 : v > 1 ? 1 : v);
const sstep = (a, b, v) => {
  const t = clamp01((v - a) / (b - a));
  return t * t * (3 - 2 * t);
};
const rgb = (c, a = 1) => `rgba(${Math.round(clamp01(c[0]) * 255)},${Math.round(clamp01(c[1]) * 255)},${Math.round(clamp01(c[2]) * 255)},${a})`;
const mixc = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
const LOOK = ["glide", "cells", "glow", "lines"].includes(params.get("look")) ? params.get("look") : "glide";
const SMOOTH = LOOK === "glide" || LOOK === "glow"; // characters at their true positions, not on the grid

// ---- palettes ----
const PAL = STARTRAILS[params.get("tint")] ?? STARTRAILS.natural;
// "colour": each star its own temperature, blue-white to orange
const starColour = (h) => PAL.star ?? mixc(STAR_COOL, STAR_HOT, h);

// ---- the sky ----
const RATE = 0.02; // radians per second the sky turns (a turn in about five minutes)
const NSTARS = 380, NTRAILS = 60; // kept sparse: a clean sky (150 trails and 700 stars read as too dense)
let W = 0, H = 0, A = 1, dpr = 1, cw = 0, ch = 0, cols = 0, rows = 0, fontPx = 10;
let POLE = [0, 0]; // in screen heights
let STARS = []; // { r, b (bearing), e (energy), ph, col, trail (radians of arc, 0 for none) }
function makeStars() {
  const r = seeded(6923);
  STARS = Array.from({ length: NSTARS }, (_, i) => {
    const trail = i < NTRAILS;
    // radius: spread over the sky so the arcs fill it; a few beyond the screen's corners
    const rad = Math.sqrt(0.002 + r() * 0.998) * 1.25;
    // brightness: most stars faint, the trailed ones bright
    const e = trail ? 0.55 + 0.43 * r() : 0.08 + 0.75 * Math.pow(r(), 3.5);
    return { r: rad, b: r() * TAU, e, ph: r() * TAU, col: starColour(r()), trail: trail ? 0.3 + 0.9 * r() : 0, h: r() };
  });
}
const starAt = (s, t) => {
  const a = s.b - RATE * t;
  return [POLE[0] + s.r * Math.cos(a), POLE[1] + s.r * Math.sin(a)];
};

// ---- the mountains: two ridges, a profile per character column ----
let FAR = [], NEAR = [], SKY = [], SKYF = []; // ridge height per column, in rows (fractional); SKY: the highest of the two, whole rows; SKYF: fractional
function ridge(keys, amp, seed) {
  const r = seeded(seed);
  const out = new Float32Array(cols);
  const octaves = [22, 47, 91].map((n, k) => ({ w: [0.74, 0.3, 0.18][k], v: Array.from({ length: n }, () => r() * 2 - 1) }));
  for (let c = 0; c < cols; c++) {
    const u = c / Math.max(1, cols - 1);
    let j = 0;
    while (j < keys.length - 2 && keys[j + 1][0] < u) j++;
    const [u0, y0] = keys[j], [u1, y1] = keys[j + 1];
    let y = y0 + (y1 - y0) * clamp01((u - u0) / (u1 - u0));
    for (const o of octaves) {
      const p = u * (o.v.length - 1), k = Math.min(o.v.length - 2, Math.floor(p)), f = p - k;
      y += (amp * o.w * (o.v[k] + (o.v[k + 1] - o.v[k]) * f)) / 100;
    }
    out[c] = (y * H) / ch;
  }
  return out;
}
function makeMountains() {
  // key points: (share of the width, height as a share of the screen); peaks rise towards the right
  FAR = ridge([[0, 0.86], [0.08, 0.84], [0.15, 0.8], [0.22, 0.85], [0.3, 0.84], [0.38, 0.79], [0.45, 0.77], [0.52, 0.82], [0.6, 0.84], [0.68, 0.79], [0.75, 0.82], [0.82, 0.78], [0.9, 0.83], [1, 0.8]], 1.6, 138);
  NEAR = ridge([[0, 0.9], [0.1, 0.88], [0.2, 0.9], [0.3, 0.92], [0.42, 0.9], [0.52, 0.93], [0.6, 0.9], [0.68, 0.85], [0.74, 0.8], [0.79, 0.74], [0.84, 0.79], [0.9, 0.84], [1, 0.86]], 2.2, 432);
  SKYF = Array.from({ length: cols }, (_, c) => Math.min(FAR[c], NEAR[c]));
  SKY = SKYF.map((v) => Math.round(v));
}

// ---- the still layer: sky glow, haze and the mountains, drawn once per resize ----
let layer = null;
function drawLayer() {
  layer = document.createElement("canvas");
  layer.width = Math.round(W * dpr);
  layer.height = Math.round(H * dpr);
  const g = layer.getContext("2d");
  g.setTransform(dpr, 0, 0, dpr, 0, 0);
  // haze over the horizon, and a faint pool of light round the pole
  const hz = g.createLinearGradient(0, H * 0.55, 0, H * 0.9);
  hz.addColorStop(0, rgb(PAL.haze, 0));
  hz.addColorStop(1, rgb(PAL.haze, 0.09));
  g.fillStyle = hz;
  g.fillRect(0, 0, W, H);
  const pg = g.createRadialGradient(POLE[0] * H, POLE[1] * H, 0, POLE[0] * H, POLE[1] * H, H * 0.45);
  pg.addColorStop(0, rgb(PAL.haze, 0.05));
  pg.addColorStop(1, rgb(PAL.haze, 0));
  g.fillStyle = pg;
  g.fillRect(0, 0, W, H);
  g.font = `400 ${fontPx}px "JetBrains Mono", ui-monospace, Menlo, Consolas, monospace`;
  g.textBaseline = "top";
  const grain = (c, r) => hash(c, r, 71);
  const range = (profile, colour, strength) => {
    // the rock, opaque, so it hides the trails behind it
    g.fillStyle = rgb(PAL.bg.map((v) => v * 1.2));
    g.beginPath();
    g.moveTo(0, H);
    g.lineTo(0, profile[0] * ch);
    for (let c = 0; c < cols; c++) g.lineTo((c + 0.5) * cw, profile[c] * ch); // smooth: only the characters keep to the grid
    g.lineTo(W, H);
    g.closePath();
    g.fill();
    for (let c = 0; c < cols; c++) {
      const top = Math.round(profile[c]);
      for (let r = top; r < rows; r++) {
        const depth = r - top, gr = grain(c, r);
        // shaded strata, lighter just under the ridge
        const layers = Math.sin(c * 0.41 + depth * 0.25) + Math.sin(c * 0.21 - depth * 0.44);
        const light = Math.max(0, 0.28 + 0.18 * layers + 0.18 * gr);
        const shade = Math.exp(-depth / 13);
        let chr = null, k = 0;
        if (depth === 0) {
          const slope = (profile[Math.min(cols - 1, c + 1)] - profile[Math.max(0, c - 1)]) / 2;
          chr = slope < -0.31 ? "/" : slope > 0.31 ? "\\" : "-";
          k = (0.7 + 0.5 * gr) * strength;
        } else if (depth < 6.5 && light > 0.7) {
          chr = "/";
          k = 0.5 * strength;
        } else if (light + gr * 0.53 > 0.71) {
          chr = gr > 0.76 ? "." : ":";
          k = light * shade * 1.2 * strength;
        }
        if (chr && k > 0.03) {
          g.fillStyle = rgb(colour.map((v) => v * k));
          g.fillText(chr, c * cw, r * ch);
        }
      }
    }
  };
  range(FAR, PAL.rock.map((v) => v * 0.62), 0.75);
  range(NEAR, PAL.rock, 1);
}

// ---- reactions ----
let lit = []; // a trail lit by a new message: { star, colour, t0, tau }
let lanterns = []; // { source, colour, star }
let flashAt = -1e9, nowT = 0, overSince = null;
// trails a reaction can use: bright, mid-sky, their star above the mountains
function usableTrails(t) {
  return STARS.slice(0, NTRAILS)
    .map((s, i) => ({ s, i }))
    .filter(({ s }) => {
      const [x, y] = starAt(s, t);
      return s.r > 0.15 && s.r < 0.75 && x > A * 0.22 && x < A - 0.05 && y > 0.05 && y < 0.6;
    });
}
onReaction((r) => {
  if (r.type === "pulse" && Array.isArray(r.colour)) {
    const pool = usableTrails(nowT).filter(({ i }) => !lanterns.some((l) => l.star === i) && !lit.some((p) => p.star === i));
    if (!pool.length) return;
    const { i } = pool[Math.floor(Math.random() * pool.length)];
    lit.push({ star: i, colour: r.colour.map((v) => v / 255), t0: nowT, tau: Math.max(1, (r.afterglow ?? 6) / 3) });
    if (lit.length > 4) lit.shift();
  } else if (r.type === "flash") flashAt = nowT;
  else if (r.type === "lanterns") {
    const items = Array.isArray(r.items) ? r.items.filter((l) => Array.isArray(l.colour)) : [];
    const next = [];
    for (const it of items.slice(0, 6)) {
      const had = lanterns.find((l) => l.source === it.source);
      let star = had?.star;
      if (star == null) {
        const pool = usableTrails(nowT).filter(({ i }) => !next.some((l) => l.star === i) && !lanterns.some((l) => l.star === i));
        if (!pool.length) continue;
        star = pool[Math.floor(Math.random() * pool.length)].i;
      }
      next.push({ source: it.source, colour: it.colour.map((v) => v / 255), star });
    }
    lanterns = next;
  }
});
// A waiting app whose star has turned off the screen (over the top, or past a
// side) can't be rested on: it moves to a free star in view
function keepLanternsInView(t) {
  for (const l of lanterns) {
    const [x, y] = starAt(STARS[l.star], t);
    if (y > 0.02 && x > 0 && x < A) continue;
    const pool = usableTrails(t).filter(({ i }) => !lanterns.some((o) => o.star === i) && !lit.some((p) => p.star === i));
    if (pool.length) l.star = pool[Math.floor(Math.random() * pool.length)].i;
  }
}
function watchHover(t) {
  if (!HOVER || !pointer.on || !lanterns.length) return void (overSince = null);
  const X = pointer.x / H, Y = pointer.y / H;
  const l = lanterns.find((l) => {
    const [x, y] = starAt(STARS[l.star], t);
    return Math.hypot(X - x, Y - y) < 0.035;
  });
  if (!l) return void (overSince = null);
  if (overSince?.source !== l.source) overSince = { source: l.source, at: performance.now() };
  else if (performance.now() - overSince.at > 800) {
    seenLantern(l.source);
    overSince = null;
  }
}

// ---- drawing ----
let canvas = null, ctx = null;
const BANDS = 14; // each hairline drawn in bands, the oldest light dimmest
const FONT = () => `400 ${fontPx}px "JetBrains Mono", ui-monospace, Menlo, Consolas, monospace`;
// a character on the grid cell holding (x, y) (screen heights); colour as a css string
function glyphAt(x, y, chr, colour) {
  const c = Math.floor((x * H) / cw), r = Math.floor((y * H) / ch);
  if (c < 0 || c >= cols || r < 0 || r >= SKY[c]) return; // off screen or behind the mountains
  ctx.fillStyle = colour;
  ctx.fillText(chr, c * cw, r * ch);
}
// where each character's ink sits, so a smooth one can be centred on its point
let INK = {};
function measureInk() {
  INK = {};
  ctx.font = FONT();
  ctx.textBaseline = "alphabetic";
  for (const chr of "-|/\\.':_*+") {
    const m = ctx.measureText(chr);
    INK[chr] = { x: (m.actualBoundingBoxRight - m.actualBoundingBoxLeft) / 2, y: (m.actualBoundingBoxDescent - m.actualBoundingBoxAscent) / 2 };
  }
}
// a character centred on (px, py) in CSS pixels, at its true position; fillStyle/globalAlpha set by the caller
function glyphSmooth(px, py, chr) {
  const c = Math.floor(px / cw);
  if (c < 0 || c >= cols || py < -ch || py > SKYF[c] * ch - ch * 0.35) return; // off screen or behind the mountains
  const k = INK[chr];
  ctx.fillText(chr, px - k.x, py - k.y);
}

// how a trail looks this frame: its colour and how much brighter than usual
function trailStyle(i, t, flash) {
  const s = STARS[i];
  const lan = lanterns.find((l) => l.star === i);
  const pu = lit.find((p) => p.star === i);
  let colour = s.col, boost = 1 + 0.8 * flash, width = 1;
  if (lan) {
    const e = echoOf(lan.source);
    colour = echoWhite(lan.colour, e);
    boost *= (1.5 + 0.3 * Math.sin(t * 1.6 + i)) * (1 + ECHO_LIGHT * e);
    width = 1.5;
  }
  if (pu) {
    const k = Math.exp(-(t - pu.t0) / pu.tau);
    colour = mixc(colour, pu.colour, k);
    boost *= 1 + 1.6 * k;
    width = 1 + 0.6 * k;
  }
  return { colour, boost, width, lan, pu };
}

// the hairline arc of one trail (looks lines and glow)
function hairline(s, st, t, strength) {
  const head = s.b - RATE * t;
  ctx.lineWidth = st.width;
  const R = s.r * H, cx = POLE[0] * H, cy = POLE[1] * H;
  for (let k = 0; k < BANDS; k++) {
    // band k runs from older (k = 0, at the tail) to newer light (at the star)
    const a0 = head + s.trail * (1 - k / BANDS), a1 = head + s.trail * (1 - (k + 1) / BANDS);
    const age = 1 - (k + 0.5) / BANDS;
    const cadence = 0.8 + 0.2 * Math.sin(a0 * 9 + s.ph) ** 2; // a little unevenness along the trail
    const alpha = Math.min(0.95, s.e * (0.12 + 0.75 * Math.pow(1 - age, 0.6)) * cadence * st.boost * 0.75 * strength);
    ctx.strokeStyle = rgb(st.colour, alpha);
    ctx.beginPath();
    ctx.arc(cx, cy, R, a1, a0); // the sky turns anticlockwise on screen (facing north): older light at larger angles
    ctx.stroke();
  }
}

// a direction (0..1 of a half turn in cells, screen y down) as one of these strokes; a slash
// only near a cell's diagonal (its own slope), else a shallow line of slashes reads as a ladder
const STROKES = ["-", "\\", "|", "/"];
const strokeOf = (o) => (o < 1 / 6 || o >= 5 / 6 ? 0 : o < 1 / 3 ? 1 : o < 2 / 3 ? 2 : 3);
// which stroke follows a line going (tx, ty) in pixels: measured in cells, so `/` is a cell's diagonal
function strokeFor(tx, ty) {
  let ang = Math.atan2(ty / ch, tx / cw);
  if (ang < 0) ang += Math.PI;
  const o = ang / Math.PI; // 0..1: 0 and 1 level, 0.5 upright; screen y points down
  return STROKES[strokeOf(o)];
}
// light along a trail: u = 0 at the star, 1 at the oldest light
function trailLight(s, st, u, a) {
  const cadence = 0.8 + 0.2 * Math.sin(a * 9 + s.ph) ** 2;
  return s.e * (0.12 + 0.9 * Math.pow(1 - u, 0.7)) * cadence * st.boost;
}
const GAP = 1.6; // glide: characters this many cells apart along a trail
const SPECK = 0.3; // below this light a trail breaks up into scattered `.` specks

// a trail as characters along its arc, at their true positions (looks glide and glow)
function trailGlide(i, s, st, t) {
  const R = s.r * H, cx = POLE[0] * H, cy = POLE[1] * H;
  const head = s.b - RATE * t, end = head + s.trail;
  ctx.fillStyle = rgb(st.colour);
  // a character and a gap apart along the arc, measured in cells along its direction (one apart joins them into a hairline)
  const stepAt = (a) => GAP / Math.hypot(Math.sin(a) / cw, Math.cos(a) / ch) / R;
  let a = head + (stepAt(head) * 1.2) / GAP; // the star itself holds the first place
  for (let n = 0; a < end; n++) {
    const sa = Math.sin(a), ca = Math.cos(a);
    const u = (a - head) / s.trail;
    const L = trailLight(s, st, u, a);
    let chr = strokeFor(-sa, ca), alpha = L;
    if (L < SPECK) {
      // the faded tail: a scattered few specks that turn with the star (keyed on n, not the screen)
      if (hash(i, n, 913) > (L / SPECK) * 0.8) {
        a += stepAt(a);
        continue;
      }
      chr = ".";
      alpha = 0.35 + L;
    }
    ctx.globalAlpha = Math.min(1, alpha * 1.15);
    glyphSmooth(cx + R * ca, cy + R * sa, chr);
    a += stepAt(a);
  }
  ctx.globalAlpha = 1;
}

// look cells: light added up per character cell, like the other wallpapers'
// renderers. A trail leaves light along its arc, shared between the four cells
// round each point by how near it is (so it moves smoothly in brightness, not
// in jumps), with its direction; each lit cell then shows the stroke for that
// direction, or a speck where the light is faint. The stars are drawn at their
// true positions on top, so they turn as smoothly as the trails behind them.
let LG = null, CR = null, CG = null, CB = null, DX = null, DY = null;
function cellsReset() {
  const n = cols * rows;
  if (!LG || LG.length !== n) {
    LG = new Float32Array(n);
    CR = new Float32Array(n);
    CG = new Float32Array(n);
    CB = new Float32Array(n);
    DX = new Float32Array(n);
    DY = new Float32Array(n);
  } else for (const b of [LG, CR, CG, CB, DX, DY]) b.fill(0);
}
// share light at (px, py) CSS px between the four nearest cells; (dx, dy) = the
// direction doubled (cos 2θ, sin 2θ in cell units), so opposite directions agree
function deposit(px, py, light, col, dx, dy) {
  const fx = px / cw - 0.5, fy = py / ch - 0.5;
  const c0 = Math.floor(fx), r0 = Math.floor(fy), wx = fx - c0, wy = fy - r0;
  for (let k = 0; k < 4; k++) {
    const c = c0 + (k & 1), r = r0 + (k >> 1);
    if (c < 0 || c >= cols || r < 0 || r >= rows) continue;
    const w = ((k & 1) ? wx : 1 - wx) * ((k >> 1) ? wy : 1 - wy) * light;
    if (w <= 0) continue;
    const j = r * cols + c;
    LG[j] += w;
    CR[j] += col[0] * w;
    CG[j] += col[1] * w;
    CB[j] += col[2] * w;
    DX[j] += dx * w;
    DY[j] += dy * w;
  }
}
function trailCells(i, s, st, t) {
  const R = s.r * H, cx = POLE[0] * H, cy = POLE[1] * H;
  const head = s.b - RATE * t, end = head + s.trail;
  const stepAt = (a) => 0.5 / Math.hypot(Math.sin(a) / cw, Math.cos(a) / ch) / R; // half a cell along the arc
  for (let a = head + stepAt(head) * 1.6; a < end; a += stepAt(a)) {
    const sa = Math.sin(a), ca = Math.cos(a);
    const L = trailLight(s, st, (a - head) / s.trail, a);
    const gx = -sa / cw, gy = ca / ch, g = gx * gx + gy * gy;
    deposit(cx + R * ca, cy + R * sa, L * 0.5, st.colour, (gx * gx - gy * gy) / g, (2 * gx * gy) / g);
  }
}
function cellsDraw() {
  ctx.textBaseline = "top";
  const at = (c, r) => (c < 0 || c >= cols || r < 0 || r >= rows ? 0 : LG[r * cols + c]);
  let last = "";
  for (let r = 0; r < rows; r++) {
    for (let c = 0; c < cols; c++) {
      const j = r * cols + c, L = LG[j];
      if (L < 0.04 || r >= SKY[c]) continue;
      const o = Math.atan2(DY[j], DX[j]) / TAU; // -0.5..0.5 = direction 0..180 degrees
      const k = strokeOf(o < 0 ? o + 1 : o);
      // the light in the cells either side: left and right of a steep line,
      // above and below a flat one, so it keeps one character per row or column
      const th = o * Math.PI, steep = Math.abs(Math.sin(th)) > Math.abs(Math.cos(th));
      const a = steep ? at(c + 1, r) : at(c, r + 1), b = steep ? at(c - 1, r) : at(c, r - 1);
      const line = L > a && L >= b; // the brightest across the line's width
      const whole = line ? L + Math.max(a, b) : L; // the line's light, wherever it sits between cells
      let chr, alpha;
      if (whole < SPECK) {
        // faint light breaks up into scattered specks
        if (hash(c, r, 913) > (whole / SPECK) * 0.9) continue;
        chr = ".";
        alpha = 0.3 + whole;
      } else if (line) {
        // the line itself: one stroke across its width; a level one slides down
        // to `_` before it steps to the next row
        chr = k === 0 && a > 0.45 * L ? "_" : STROKES[k];
        alpha = (L + 0.5 * Math.max(a, b)) * 1.15;
      } else {
        // beside the line: a speck on the side nearest it (a level line: `.` above, `'` below)
        chr = k === 0 && b > a ? "'" : ".";
        alpha = 0.2 + L * 0.5;
      }
      const css = rgb([CR[j] / L, CG[j] / L, CB[j] / L]);
      if (css !== last) ctx.fillStyle = last = css;
      ctx.globalAlpha = Math.min(1, alpha);
      ctx.fillText(chr, c * cw, r * ch);
    }
  }
  ctx.globalAlpha = 1;
}
let debugMs = 0;
function render(now) {
  const t0 = performance.now();
  const t = STILL ? STILL_AT : frozenAt != null ? frozenAt : reduced ? 40 : (now - start) / 1000 + 40;
  nowT = t;
  const flash = Math.max(0, 1 - (t - flashAt) / 0.8);
  lit = lit.filter((p) => t - p.t0 < p.tau * 6);
  keepLanternsInView(t);
  watchHover(t);
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.fillStyle = rgb(PAL.bg);
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  const styles = Array.from({ length: NTRAILS }, (_, i) => trailStyle(i, t, flash));

  // hairlines: thin arcs round the pole, clipped above the mountains
  if (LOOK === "lines" || LOOK === "glow") {
    ctx.save();
    ctx.beginPath();
    ctx.moveTo(0, 0);
    ctx.lineTo(0, SKYF[0] * ch);
    for (let c = 0; c < cols; c++) ctx.lineTo((c + 0.5) * cw, SKYF[c] * ch);
    ctx.lineTo(W, 0);
    ctx.closePath();
    ctx.clip();
    ctx.globalCompositeOperation = "lighter";
    ctx.lineCap = "round";
    for (let i = 0; i < NTRAILS; i++) hairline(STARS[i], styles[i], t, LOOK === "glow" ? 0.4 : 1);
    ctx.restore();
    ctx.globalCompositeOperation = "source-over";
  }

  ctx.font = FONT();
  if (LOOK === "lines") {
    // the first version: dots along the newer part of each trail
    ctx.textBaseline = "top";
    for (let i = 0; i < NTRAILS; i++) {
      const s = STARS[i], st = styles[i];
      const colour = st.lan ? st.colour : st.pu ? mixc(s.col, st.pu.colour, Math.exp(-(t - st.pu.t0) / st.pu.tau)) : s.col;
      const step = (cw * 3.5) / (s.r * H); // about every three or four characters
      const head = s.b - RATE * t;
      for (let a = step; a < s.trail * 0.3; a += step) {
        const k = 1 - a / (s.trail * 0.3);
        const alpha = s.e * 0.5 * k * (1 + 0.8 * flash);
        if (alpha < 0.06) continue;
        glyphAt(POLE[0] + s.r * Math.cos(head + a), POLE[1] + s.r * Math.sin(head + a), ".", rgb(colour, alpha));
      }
    }
  } else if (SMOOTH) {
    ctx.textBaseline = "alphabetic";
    for (let i = 0; i < NTRAILS; i++) trailGlide(i, STARS[i], styles[i], t);
  } else {
    cellsReset();
    for (let i = 0; i < NTRAILS; i++) trailCells(i, STARS[i], styles[i], t);
    cellsDraw();
  }

  // the stars themselves
  ctx.textBaseline = "alphabetic";
  for (let i = 0; i < NSTARS; i++) {
    const s = STARS[i];
    const lan = i < NTRAILS && styles[i].lan;
    const tw = reduced ? 0.95 : 0.91 + 0.08 * Math.sin(t * 1.62 + s.ph);
    const e = s.e * tw * (1 + 0.6 * flash) * (lan ? 1.3 * (1 + ECHO_LIGHT * echoOf(lan.source)) : 1);
    if (e < 0.05) continue;
    const chr = e > 0.74 ? "*" : e > 0.46 ? "+" : e > 0.22 ? ":" : ".";
    const [x, y] = starAt(s, t);
    const colour = lan ? mixc(lan.colour, [1, 1, 1], 0.25) : s.col;
    if (LOOK !== "lines") {
      // at its true position, so it turns as smoothly as its trail
      ctx.fillStyle = rgb(colour, Math.min(1, 0.25 + e));
      glyphSmooth(x * H, y * H, chr);
    }
    else glyphAt(x, y, chr, rgb(colour, Math.min(1, 0.25 + e)));
  }
  // the pole star, steady, with a little cross of light
  ctx.textBaseline = "top";
  const pc = Math.floor((POLE[0] * H) / cw), pr = Math.floor((POLE[1] * H) / ch);
  const pole = (dc, dr, chr, a) => {
    ctx.fillStyle = rgb(mixc(PAL.star ?? [0.95, 0.96, 1], [1, 1, 1], 0.3), a);
    ctx.fillText(chr, (pc + dc) * cw, (pr + dr) * ch);
  };
  pole(0, 0, "*", 1);
  pole(1, 0, ".", 0.4);
  pole(-1, 0, ".", 0.4);
  pole(0, 1, ":", 0.3);
  pole(0, -1, ":", 0.3);

  // the mountains in front of it all
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.drawImage(layer, 0, 0);
  debugMs =debugMs * 0.9 + (performance.now() - t0) * 0.1;
}

// ?debug: window.__startrails() = { look, ms a frame (smoothed), lantern stars on screen in px }; __startrailsStep(t) freezes time, null resumes
let frozenAt = null;
if (params.has("debug")) {
  window.__startrails = () => ({
    look: LOOK,
    ms: +debugMs.toFixed(2),
    cells: cols * rows,
    trails: STARS.slice(0, NTRAILS)
      .map((s) => starAt(s, nowT).map((v) => Math.round(v * H)))
      .filter(([x, y]) => x > 0 && x < W && y > 0 && y < H * 0.7),
    lanterns: lanterns.map((l) => {
      const [x, y] = starAt(STARS[l.star], nowT);
      return { source: l.source, x: Math.round(x * H), y: Math.round(y * H) };
    }),
  });
  window.__startrailsStep = (t) => {
    frozenAt = t;
    render(performance.now());
  };
}

function resize() {
  dpr = STILL ? 1 : devicePixelRatio || 1;
  W = innerWidth;
  H = innerHeight;
  A = W / H;
  canvas.width = Math.round(W * dpr);
  canvas.height = Math.round(H * dpr);
  fontPx = Math.max(6, Math.min(11, H / 115));
  const m = document.createElement("canvas").getContext("2d");
  m.font = `400 ${fontPx}px "JetBrains Mono", ui-monospace, Menlo, Consolas, monospace`;
  // a whole number of device pixels per character (no gaps creeping in)
  cw = Math.max(1, Math.round(m.measureText("M").width * dpr)) / dpr;
  ch = fontPx * 1.05;
  cols = Math.ceil(W / cw);
  rows = Math.ceil(H / ch);
  // the pole: a little right of centre and high, the left fifth stays quiet for desktop icons
  POLE = A > 1.2 ? [A * 0.6, 0.3] : [A * 0.5, 0.3];
  makeMountains();
  drawLayer();
  measureInk();
}

let start = performance.now();
canvas = document.createElement("canvas");
canvas.className = "canvas-wall";
canvas.setAttribute("role", "img");
canvas.setAttribute("aria-label", "Star trails: a long exposure of the night sky, stars drawing arcs around the pole star above dark mountains, in text characters.");
document.body.appendChild(canvas);
ctx = canvas.getContext("2d");
document.documentElement.dataset.renderer = "cpu";
makeStars();

if (STILL) {
  fontReady().then(() => {
    resize();
    render(0);
    sendStill(canvas);
  });
} else {
  resize();
  addEventListener("resize", () => {
    resize();
    render(performance.now());
  });
  fontReady().then(() => {
    resize();
    render(performance.now());
  });
  paceFrames(reduced ? 1 : preview ? 8 : num("fps", 20, 10, 30), render);
}
