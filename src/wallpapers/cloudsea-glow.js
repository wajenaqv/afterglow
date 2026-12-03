// Cloud sea, the glow look: shimmer's treatment (shimmer.js, pond.js) for the
// sea of cloud. The light is cloudsea-light.js's, unchanged; only the drawing
// is new. The first look drew every cell as a solid coloured character, which
// read as pixel art (owner). Now, as on shimmer:
//
//   - a smooth wash of colour behind everything: each cell's light, tone-mapped
//     and dimmed, blended between cells, so the glow band, the shaded swells and
//     the night sky are one soft picture;
//   - characters `.:;+*#@` only where there is real light (the crests' rims,
//     the horizon line, the brightest band), in the light's own hue;
//   - stars as points with a round bloom and a thin cross flare (no longer drawn
//     into the light). The crests have no glinting points: clouds don't glitter.
//
// Two looks to choose from (?look=): `glow` a stronger wash with fewer
// characters, and `ink` (default, owner picked) a dimmer wash with more of the light carried by
// characters. ?look=old is the first look (cloudsea-old.js).
//
// Cheap on purpose: the scene maths runs once per character cell, never per
// pixel. The screen pass only reads the cells.
//
// One piece of maths, twice: `compute` (JS, the CPU renderer) and LIGHT_FS
// (GLSL, the GPU renderer) are the same. Keep them in step, and compare
// ?render=cpu with ?render=gpu after any change.

import { params, num, hash, cssRGB, STILL, STILL_AT, fontReady, sendStill, paceFrames, wholePx } from "./common.js";
import { wantGPU } from "./gpu.js";
import { GLYPH_GLSL, QUAD_VS, buildAtlas, compile, floatTex, gpuContext } from "./glyph-atlas.js";
import { seaLight, SEA_GLSL, bindSea, EX, DUSK, REACT, PULSES, HZ, f1, flashAmt } from "./cloudsea-light.js";

const reduced = !STILL && matchMedia("(prefers-reduced-motion: reduce)").matches;
const preview = params.has("preview");

// ---- the looks ----
// wash: how bright the wash behind the characters is; wexp, wpow: its tone
// map (the power keeps the shade between the crests dark).
// A cell gets a character where its light stands above the light round it
// (the softened average times lift) by more than t0; gain: character light per
// unit above that. So the crests' rims, the horizon line and the brightest
// streaks carry characters, and the smooth glow is left to the wash.
const LOOKS = {
  glow: { wash: 0.7, wexp: 2.0, wpow: 1.6, lift: 1.0, t0: 0.015, gain: 7 },
  ink: { wash: 0.4, wexp: 2.0, wpow: 1.8, lift: 0.85, t0: 0.01, gain: 8 },
};
const LOOK = LOOKS[params.get("look")] ?? LOOKS.ink; // ink is the default (owner, 2026-12-03)
// a flash: its strength against the first look's (the light goes with its
// square, so about 0.4 as bright; the full flash lifted the whole wash about
// fourfold, a flash bang)
const FLASH_GAIN = 0.65;
REACT.flashGain = FLASH_GAIN;

const RAMP = ".:;+*#@"; // no - or =: rows of them read as scanlines
const EDGES = [0.07, 0.2, 0.38, 0.6, 0.95, 1.6, 2.3]; // light -> which of RAMP
const POINT = 2.4; // how much a point of light adds to its cell's light
const REACH_X = 3, REACH_Y = 2; // cells a point's bloom reaches, each way
// the points are stars only (crest glints were dropped: clouds don't glitter);
// the share of sky cells holding one, more as the glow cools
const STAR0 = 0.0025, STAR1 = 0.004, STARK = 0.55;
// the wash is softened over the cells round it (binomial 5 x 5, about one
// cell's spread each way): the crests' outlines are sharp in the light, and
// cell-sized steps in the wash read as pixel art again
const BLUR = [1 / 16, 4 / 16, 6 / 16, 4 / 16, 1 / 16];

const smooth = (a, b, v) => {
  const t = Math.min(1, Math.max(0, (v - a) / (b - a)));
  return t * t * (3 - 2 * t);
};
const clamp01 = (v) => Math.min(1, Math.max(0, v));

// ---- the CPU renderer's cells ----
let dims = null; // { W, H, A, dpr, cw, ch, cols, rows, fontPx, font }
let cells = null;
let nowT = 20;
function layoutCells() {
  const { cols, rows } = dims, n = cols * rows;
  cells = {
    // a point's light, the point, far, the cell's own light (luminance), its dice
    pt: new Float32Array(n), s: new Float32Array(n), far: new Float32Array(n), y: new Float32Array(n), dice: new Float32Array(n),
    // the wash and the cell's light (4 a cell), softened, and the light's colour
    wash: new Float32Array(n * 4), soft: new Float32Array(n * 4), col: new Float32Array(n * 3),
  };
}

// LIGHT_FS in JS: every cell's light at time t
const o = [0, 0, 0];
function compute(t) {
  const { cols, rows, cw, ch, H, A } = dims, C = cells;
  const pix = cw / H, fl = flashAmt(t);
  for (let r = 0; r < rows; r++)
    for (let c = 0; c < cols; c++) {
      const i = r * cols + c, x = ((c + 0.5) * cw) / H, y = ((r + 0.5) * ch) / H;
      seaLight(x, y, A, t, o, pix, false);
      const Y = 0.3 * o[0] + 0.59 * o[1] + 0.11 * o[2];
      let s = 0; // only stars are points: clouds do not glitter (owner, 2026-12-03)
      const m = Math.max(o[0], o[1], o[2], 1e-3);
      let hr = o[0] / m, hg = o[1] / m, hbl = o[2] / m;
      if (EX.sky && EX.up > 0.3 && hash(c, r, 9) < STAR0 + STAR1 * (1 - DUSK.D)) {
        const st = STARK * (0.4 + 0.6 * hash(c, r, 10)) * (0.6 + 0.4 * Math.sin(t * 2 + hash(c, r, 11) * 6.283));
        if (st > s) {
          s = st;
          hr = 0.85, hg = 0.88, hbl = 1;
        }
      }
      s *= 1 + 0.8 * fl;
      C.pt[i] = POINT * s;
      C.s[i] = s;
      C.far[i] = EX.sky ? 0.6 : clamp01(1 - (y - HZ) / 0.6);
      C.y[i] = Y;
      C.dice[i] = 0.7 + 0.6 * hash(c, r, 8);
      const j = i * 4;
      C.wash[j] = LOOK.wash * (1 - Math.exp(-LOOK.wexp * o[0])) ** LOOK.wpow;
      C.wash[j + 1] = LOOK.wash * (1 - Math.exp(-LOOK.wexp * o[1])) ** LOOK.wpow;
      C.wash[j + 2] = LOOK.wash * (1 - Math.exp(-LOOK.wexp * o[2])) ** LOOK.wpow;
      C.wash[j + 3] = Y;
      C.col[i * 3] = hr;
      C.col[i * 3 + 1] = hg;
      C.col[i * 3 + 2] = hbl;
    }
}

// BLUR_FS in JS: the wash and the light softened into cells.soft
function soften() {
  const { cols, rows } = dims, Wa = cells.wash, S = cells.soft;
  for (let r = 0; r < rows; r++)
    for (let c = 0; c < cols; c++) {
      let a = 0, b = 0, d = 0, e = 0;
      for (let dy = -2; dy <= 2; dy++) {
        const rr = Math.min(rows - 1, Math.max(0, r + dy)), wy = BLUR[dy + 2];
        for (let dx = -2; dx <= 2; dx++) {
          const j = (rr * cols + Math.min(cols - 1, Math.max(0, c + dx))) * 4, w = wy * BLUR[dx + 2];
          a += Wa[j] * w;
          b += Wa[j + 1] * w;
          d += Wa[j + 2] * w;
          e += Wa[j + 3] * w;
        }
      }
      const j = (r * cols + c) * 4;
      S[j] = a;
      S[j + 1] = b;
      S[j + 2] = d;
      S[j + 3] = e;
    }
}
// a cell's character light: how far its light stands above the light round it
const glyphLight = (Y, avg, dice) => Math.max(Y - LOOK.lift * avg - LOOK.t0, 0) * LOOK.gain * dice;

// ---- the GPU renderer ----
const BLUR_FS = `#version 300 es
precision highp float;
uniform sampler2D uW;
out vec4 o;
const float BLUR[5] = float[5](${BLUR.map(f1).join(", ")});
void main() {
  ivec2 c = ivec2(gl_FragCoord.xy), size = textureSize(uW, 0);
  vec4 s = vec4(0.0);
  for (int dy = -2; dy <= 2; dy++)
    for (int dx = -2; dx <= 2; dx++) s += BLUR[dx + 2] * BLUR[dy + 2] * texelFetch(uW, clamp(c + ivec2(dx, dy), ivec2(0), size - 1), 0);
  o = s;
}`;
const LIGHT_FS = `#version 300 es
precision highp float;
uniform vec2 uCell, uRes; // CSS px
layout(location = 0) out vec4 o0; // a point's light, the point, far, the cell's light
layout(location = 1) out vec4 o1; // the wash, the cell's light (softened next)
layout(location = 2) out vec4 o2; // the light's colour, the cell's dice
${SEA_GLSL}
void main() {
  ivec2 c = ivec2(gl_FragCoord.xy);
  vec2 P = (vec2(c) + 0.5) * uCell / uRes.y;
  vec3 o = seaLight(P.x, P.y, uCell.x / uRes.y);
  float Y = dot(o, vec3(0.3, 0.59, 0.11));
  float s = 0.0; // only stars are points: clouds do not glitter
  vec3 hue = o / max(max(o.r, max(o.g, o.b)), 1e-3);
  if (exSky && exUp > 0.3 && hash3(c.x, c.y, 9) < ${f1(STAR0)} + ${f1(STAR1)} * (1.0 - uD)) {
    float st = ${f1(STARK)} * (0.4 + 0.6 * hash3(c.x, c.y, 10)) * (0.6 + 0.4 * sin(uT * 2.0 + hash3(c.x, c.y, 11) * 6.283));
    if (st > s) {
      s = st;
      hue = vec3(0.85, 0.88, 1.0);
    }
  }
  s *= 1.0 + 0.8 * uFlash / ${f1(FLASH_GAIN)};
  float far = exSky ? 0.6 : clamp(1.0 - (P.y - HZ) / 0.6, 0.0, 1.0);
  o0 = vec4(${f1(POINT)} * s, s, far, Y);
  o1 = vec4(${f1(LOOK.wash)} * pow(1.0 - exp(-${f1(LOOK.wexp)} * o), vec3(${f1(LOOK.wpow)})), Y);
  o2 = vec4(hue, 0.7 + 0.6 * hash3(c.x, c.y, 8));
}`;

// The bloom of a point `s` bright, `far` (0 near, 1 far off), at offset r (CSS
// px) from its cell's centre: a round glow and a thin cross, faded out before
// the edge of the cells looked at so none is cut off square. Shimmer's, as is.
// bloomAt() below is the same in JS.
const BLOOM_GLSL = `
float bloomAt(float s, float far, vec2 r) {
  float size = uCell.y * (0.34 + 0.26 * min(s, 1.6)) * (1.35 - 0.55 * far);
  float round = exp(-dot(r, r) / (size * size));
  float flare = exp(-abs(r.y) / 1.1) * exp(-abs(r.x) / (size * 1.6)) + exp(-abs(r.x) / 1.1) * exp(-abs(r.y) / (size * 1.1));
  float fade = (1.0 - smoothstep(0.55, 1.0, abs(r.x) / (${f1(REACH_X + 0.5)} * uCell.x))) * (1.0 - smoothstep(0.55, 1.0, abs(r.y) / (${f1(REACH_Y + 0.5)} * uCell.y)));
  return (round + 0.55 * flare) * fade;
}`;
const bloomSize = (s, far, ch) => ch * (0.34 + 0.26 * Math.min(s, 1.6)) * (1.35 - 0.55 * far);
function bloomAt(size, rx, ry, cw, ch) {
  const round = Math.exp(-(rx * rx + ry * ry) / (size * size));
  const flare = Math.exp(-Math.abs(ry) / 1.1) * Math.exp(-Math.abs(rx) / (size * 1.6)) + Math.exp(-Math.abs(rx) / 1.1) * Math.exp(-Math.abs(ry) / (size * 1.1));
  const fade = (1 - smooth(0.55, 1, Math.abs(rx) / ((REACH_X + 0.5) * cw))) * (1 - smooth(0.55, 1, Math.abs(ry) / ((REACH_Y + 0.5) * ch)));
  return (round + 0.55 * flare) * fade;
}

const SCREEN_FS = `#version 300 es
precision highp float;
uniform sampler2D uL0, uL1, uL2;
uniform vec2 uCell;
uniform float uDpr, uCanvasH;
out vec4 o;
${GLYPH_GLSL}
${BLOOM_GLSL}
void main() {
  vec2 css = vec2(gl_FragCoord.x, uCanvasH - gl_FragCoord.y) / uDpr;
  ivec2 size = textureSize(uL0, 0);
  ivec2 c = clamp(ivec2(floor(css / uCell)), ivec2(0), size - 1);
  // behind the characters: the cells' wash, blended smoothly
  vec3 col = texture(uL1, css / (uCell * vec2(size))).rgb;
  vec4 here = texelFetch(uL0, c, 0), rgbDice = texelFetch(uL2, c, 0);
  // and the bloom of the points in this cell and the cells round it
  for (int dy = -${REACH_Y}; dy <= ${REACH_Y}; dy++)
    for (int dx = -${REACH_X}; dx <= ${REACH_X}; dx++) {
      ivec2 n = c + ivec2(dx, dy);
      if (n.x < 0 || n.y < 0 || n.x >= size.x || n.y >= size.y) continue;
      vec4 a = texelFetch(uL0, n, 0);
      if (a.y < 0.04) continue;
      vec3 scol = mix(texelFetch(uL2, n, 0).rgb, vec3(1.0), 0.45);
      col += scol * (0.6 * a.y * bloomAt(a.y, a.z, css - (vec2(n) + 0.5) * uCell));
    }
  // the cell's character: . : ; + * # @ by brightness
  float g = max(here.w - ${f1(LOOK.lift)} * texelFetch(uL1, c, 0).a - ${f1(LOOK.t0)}, 0.0) * ${f1(LOOK.gain)} * rgbDice.a + here.x;
  if (g > ${f1(EDGES[0])}) {
    float slot = ${EDGES.slice(1).map((e, i) => `g < ${f1(e)} ? ${i}.0 : `).join("")}${EDGES.length - 1}.0;
    vec3 gcol = rgbDice.rgb;
    vec3 ink = gcol * (0.3 + 0.7 * clamp(g * 0.9, 0.0, 1.0));
    ink = mix(ink, vec3(1.0), clamp((g - 1.2) * 0.6, 0.0, 0.85));
    vec3 q = clamp(floor(ink * 255.0 / 6.0 + 0.5) * 6.0, 0.0, 255.0); // colours in steps of 6, like the CPU's
    col += q / 255.0 * glyphInk(slot, q, (css - vec2(c) * uCell) * uDpr);
  }
  o = vec4(col, 1.0);
}`;

function createGL(canvas) {
  const gl = gpuContext(canvas, STILL);
  if (!gl) return null;
  let light, blur, screen;
  try {
    light = compile(gl, QUAD_VS, LIGHT_FS);
    blur = compile(gl, QUAD_VS, BLUR_FS);
    screen = compile(gl, QUAD_VS, SCREEN_FS);
  } catch (e) {
    console.warn("afterglow: GPU cloud sea unavailable, using the CPU:", e.message);
    return null;
  }
  const vao = gl.createVertexArray();
  const atlas = gl.createTexture();
  let g = null;
  return {
    resize() {
      const { dpr, cw, ch, cols, rows, fontPx, font } = dims;
      if (g) g.tex.forEach((t) => gl.deleteTexture(t)), gl.deleteTexture(g.soft), gl.deleteFramebuffer(g.fbo), gl.deleteFramebuffer(g.sfbo);
      // three cell-sized textures drawn in one pass, then the wash softened
      // into a fourth, which is read blended
      const tex = [0, 1, 2].map(() => floatTex(gl, cols, rows));
      const soft = floatTex(gl, cols, rows);
      gl.bindTexture(gl.TEXTURE_2D, soft);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      const fbo = gl.createFramebuffer();
      gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);
      tex.forEach((t, i) => gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0 + i, gl.TEXTURE_2D, t, 0));
      gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1, gl.COLOR_ATTACHMENT2]);
      const sfbo = gl.createFramebuffer();
      gl.bindFramebuffer(gl.FRAMEBUFFER, sfbo);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, soft, 0);
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      g = { tex, fbo, soft, sfbo, ...buildAtlas(gl, atlas, RAMP, { cw, ch, dpr, fontPx, font }) };
    },
    draw(t) {
      if (!g) return;
      const { W, H, A, dpr, cw, ch, cols, rows } = dims;
      gl.bindVertexArray(vao);
      // 1. every cell's light (the textures are not bound for reading meanwhile)
      for (let i = 0; i < 4; i++) {
        gl.activeTexture(gl.TEXTURE0 + i);
        gl.bindTexture(gl.TEXTURE_2D, null);
      }
      gl.bindFramebuffer(gl.FRAMEBUFFER, g.fbo);
      gl.viewport(0, 0, cols, rows);
      gl.useProgram(light.p);
      gl.uniform2f(light.u.uCell, cw, ch);
      gl.uniform2f(light.u.uRes, W, H);
      bindSea(gl, light.u, t, A, false);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      // 2. the wash softened
      gl.bindFramebuffer(gl.FRAMEBUFFER, g.sfbo);
      gl.useProgram(blur.p);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, g.tex[1]);
      gl.uniform1i(blur.u.uW, 0);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      // 3. characters, wash and bloom to the screen
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.useProgram(screen.p);
      [g.tex[0], g.soft, g.tex[2]].forEach((tx, i) => {
        gl.activeTexture(gl.TEXTURE0 + i);
        gl.bindTexture(gl.TEXTURE_2D, tx);
        gl.uniform1i(screen.u[`uL${i}`], i);
      });
      gl.activeTexture(gl.TEXTURE3);
      gl.bindTexture(gl.TEXTURE_2D, atlas);
      gl.uniform1i(screen.u.uAtlas, 3);
      gl.uniform1f(screen.u.uAtlasW, g.slotW);
      gl.uniform1f(screen.u.uAtlasH, g.slotH);
      gl.uniform2f(screen.u.uCell, cw, ch);
      gl.uniform1f(screen.u.uDpr, dpr);
      gl.uniform1f(screen.u.uCanvasH, canvas.height);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
  };
}

// ---- the CPU renderer ----
function createCPU(canvas) {
  const ctx = canvas.getContext("2d", { alpha: false });
  if (!ctx) return null;
  const small = document.createElement("canvas"); // the wash: one pixel per cell, drawn stretched and blended
  const sctx = small.getContext("2d");
  let img = null;
  const sprites = new Map(); // a point's bloom, by size and colour
  const styles = new Map();
  const SIZES = 14;
  function sprite(sizeStep, r, g, b) {
    const key = (sizeStep << 15) | ((r >> 3) << 10) | ((g >> 3) << 5) | (b >> 3);
    let s = sprites.get(key);
    if (s) return s;
    if (sprites.size > 600) sprites.clear();
    const { dpr, cw, ch } = dims;
    const size = ch * (0.26 + (sizeStep / (SIZES - 1)) * 0.78); // bloomSize() runs from 0.27 to 1.02 rows
    const w = Math.ceil((2 * REACH_X + 1) * cw * dpr), h = Math.ceil((2 * REACH_Y + 1) * ch * dpr);
    s = document.createElement("canvas");
    s.width = w;
    s.height = h;
    const sc = s.getContext("2d"), d = sc.createImageData(w, h);
    for (let y = 0; y < h; y++)
      for (let x = 0; x < w; x++) {
        const v = bloomAt(size, (x + 0.5 - w / 2) / dpr, (y + 0.5 - h / 2) / dpr, cw, ch);
        const p = (y * w + x) * 4;
        d.data[p] = r;
        d.data[p + 1] = g;
        d.data[p + 2] = b;
        d.data[p + 3] = Math.min(255, (v / 2.2) * 255); // the middle is up to 2.1: drawn 2.2 times as strong
      }
    sc.putImageData(d, 0, 0);
    sprites.set(key, s);
    return s;
  }
  function style(r, g, b) {
    const key = (r << 16) | (g << 8) | b;
    let s = styles.get(key);
    if (!s) styles.set(key, (s = `rgb(${r},${g},${b})`));
    return s;
  }
  return {
    resize() {
      const { dpr, cols, rows, font } = dims;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.font = font;
      ctx.textBaseline = "top";
      small.width = cols;
      small.height = rows;
      img = sctx.createImageData(cols, rows);
      for (let i = 3; i < img.data.length; i += 4) img.data[i] = 255;
      sprites.clear();
      layoutCells();
    },
    draw(t) {
      if (!cells) return;
      const { cw, ch, cols, rows } = dims, n = cols * rows, C = cells;
      compute(t);
      soften();
      ctx.globalCompositeOperation = "source-over";
      ctx.globalAlpha = 1;
      for (let i = 0; i < n; i++) {
        img.data[i * 4] = Math.min(255, C.soft[i * 4] * 255);
        img.data[i * 4 + 1] = Math.min(255, C.soft[i * 4 + 1] * 255);
        img.data[i * 4 + 2] = Math.min(255, C.soft[i * 4 + 2] * 255);
      }
      sctx.putImageData(img, 0, 0);
      ctx.imageSmoothingEnabled = true;
      ctx.imageSmoothingQuality = "low"; // plain blending between cells, like the GPU's
      ctx.drawImage(small, 0, 0, cols * cw, rows * ch);
      // light adds up from here on
      ctx.globalCompositeOperation = "lighter";
      const bw = (2 * REACH_X + 1) * cw, bh = (2 * REACH_Y + 1) * ch;
      const groups = new Map();
      for (let r = 0; r < rows; r++)
        for (let c = 0; c < cols; c++) {
          const i = r * cols + c, s = C.s[i], g = glyphLight(C.y[i], C.soft[i * 4 + 3], C.dice[i]) + C.pt[i];
          if (s >= 0.04) {
            const size = bloomSize(s, C.far[i], ch);
            const step = Math.max(0, Math.min(SIZES - 1, Math.round(((size / ch - 0.26) / 0.78) * (SIZES - 1))));
            const j = i * 3;
            const sp = sprite(step, Math.round((C.col[j] * 0.55 + 0.45) * 255), Math.round((C.col[j + 1] * 0.55 + 0.45) * 255), Math.round((C.col[j + 2] * 0.55 + 0.45) * 255));
            // 0.6 s of the bloom; the sprite holds it 2.2 times too dim
            for (let a = 0.6 * s * 2.2; a > 0.01; a -= 1) {
              ctx.globalAlpha = Math.min(1, a);
              ctx.drawImage(sp, (c + 0.5) * cw - bw / 2, (r + 0.5) * ch - bh / 2, bw, bh);
            }
          }
          if (g > EDGES[0]) {
            let slot = 0;
            while (slot < EDGES.length - 1 && g >= EDGES[slot + 1]) slot++;
            const j = i * 3, k = 0.3 + 0.7 * clamp01(g * 0.9), wh = Math.min(0.85, Math.max(0, (g - 1.2) * 0.6));
            const q = (v) => Math.max(0, Math.min(255, Math.round(((v * k + (1 - v * k) * wh) * 255) / 6) * 6));
            const st = style(q(C.col[j]), q(C.col[j + 1]), q(C.col[j + 2]));
            let list = groups.get(st);
            if (!list) groups.set(st, (list = []));
            list.push(c, r, RAMP[slot]);
          }
        }
      ctx.globalAlpha = 1;
      for (const [st, list] of groups) {
        ctx.fillStyle = st;
        for (let i = 0; i < list.length; i += 3) ctx.fillText(list[i + 2], list[i] * cw, list[i + 1] * ch);
      }
      ctx.globalCompositeOperation = "source-over";
    },
  };
}

// ---- the page ----
const LABEL = "A sea of cloud seen from above after sunset: a band of glow along the horizon and rolling swells of cloud, their crests lit from behind, drawn in glowing characters over a soft wash of light.";
function newCanvas() {
  const c = document.createElement("canvas");
  c.className = "canvas-wall";
  c.setAttribute("role", "img");
  c.setAttribute("aria-label", LABEL);
  return c;
}
let canvas = newCanvas();
document.body.appendChild(canvas);
document.body.style.background = `rgb(${cssRGB("--bg").join(",")})`;
let R = wantGPU() ? createGL(canvas) : null;
function useCPU() {
  // a canvas that was (or was tried as) WebGL stays WebGL: start a fresh one
  const fresh = newCanvas();
  canvas.replaceWith(fresh);
  canvas = fresh;
  R = createCPU(canvas);
  document.documentElement.dataset.renderer = "cpu";
}
if (R) {
  document.documentElement.dataset.renderer = "gpu";
  canvas.addEventListener("webglcontextlost", (e) => {
    e.preventDefault();
    console.warn("afterglow: GPU context lost, switching cloud sea to the CPU");
    useCPU();
    resize();
    render(performance.now());
  });
} else useCPU();

const measure = document.createElement("canvas").getContext("2d"); // for character widths
function resize() {
  const dpr = STILL ? 1 : devicePixelRatio || 1; // stills are exactly the size asked for
  const W = innerWidth, H = innerHeight;
  canvas.width = Math.round(W * dpr);
  canvas.height = Math.round(H * dpr);
  const fontPx = Math.max(6, Math.min(11, H / 110));
  const font = `700 ${fontPx}px "JetBrains Mono", ui-monospace, Menlo, Consolas, monospace`;
  measure.font = font;
  const cw = wholePx(measure.measureText("M").width, dpr), ch = wholePx(fontPx * 1.02, dpr);
  dims = { W, H, A: W / H, dpr, cw, ch, cols: Math.ceil(W / cw), rows: Math.ceil(H / ch), fontPx, font };
  R.resize();
}

const start = performance.now();
let lastMs = 0;
function render(now) {
  nowT = STILL ? STILL_AT : reduced ? 20 : (now - start) / 1000 + 20;
  REACT.now = nowT;
  const t0 = performance.now();
  R.draw(nowT);
  lastMs = performance.now() - t0;
}

if (params.has("debug")) {
  // counts and the time the last frame took here (on the GPU: only the calls, not the drawing)
  window.__cloudsea = () => ({ renderer: document.documentElement.dataset.renderer, cells: dims.cols * dims.rows, cols: dims.cols, rows: dims.rows, frameMs: +lastMs.toFixed(2), t: +nowT.toFixed(2), pulses: PULSES.map((p) => ({ at: +p.at.toFixed(2), life: p.life })) });
  window.__cloudseaStep = (t) => {
    REACT.now = t;
    R.draw(t);
  };
}

if (STILL) {
  // one frame at the chosen moment, handed to the stills page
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
  document.fonts?.ready.then(() => {
    resize();
    render(performance.now());
  });
  // ?fps lowers the rate (Settings → performance), never raises it. The CPU
  // version does the scene maths in JS, so it runs slower
  const rate = document.documentElement.dataset.renderer === "gpu" ? 20 : 10; // the CPU: ~60 ms a frame at 1600x900
  paceFrames(reduced ? 1 : preview ? 8 : Math.min(rate, num("fps", rate, 10, 60)), render);
}
