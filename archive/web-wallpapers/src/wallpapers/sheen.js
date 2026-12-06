// Sheen: the renderer marble.js and satin.js share. Shimmer's and pond's
// treatment (shimmer.js, cloudsea-glow.js), with dense characters:
//
//   - a smooth wash of colour behind everything: each cell's light, tone-mapped
//     and dimmed, softened over the cells round it and blended between cells,
//     so the picture glows as one soft surface (the owner's "satin" look);
//   - a character in nearly every lit cell, drawn along the way the scene's
//     lines run there (- / | \, = where the light is brightest and flat, . where
//     it is faint), brighter where the light stands above the light round it.
//
// A scene gives the light of one cell, once in GLSL and once in JS (the same
// maths, keep them in step and compare ?render=cpu with ?render=gpu):
//
//   startSheen({
//     label,                     the canvas's aria-label
//     debug,                     window.__<debug>() and __<debug>Step(t) with ?debug
//     glsl,                      uniforms + `vec3 cellLight(vec2 P, vec2 pix, out vec2 dir)`
//                                (P: the cell's centre in screen heights, pix: one cell
//                                in screen heights; dir: the way the lines run, in px)
//     light(x, y, pix, out, dir, c, r)  the same in JS: out = rgb, dir = [dx, dy]
//                                (c, r: the cell, for what cpuFrame worked out)
//     cpuFrame(dims)             optional, each CPU frame before the cells: a place to
//                                work out per-cell tables once (the GPU's forward
//                                differences are just the next cell's value)
//     frame(t, dims)             each frame before drawing: reactions, the hover test
//     bind(gl, u, dims)          the GPU: set the scene's uniforms
//     layout(dims)               optional, after every resize
//     look                       { wash, wexp, wpow, lift, t0, gain, base }; with ramp: "...",
//                                characters by brightness from that ramp instead of strokes
//                                (planet.js): faint cells break up into specks
//   })
//
// The scene maths runs once per character cell, never per pixel.

import { params, num, hash, cssRGB, STILL, STILL_AT, fontReady, sendStill, paceFrames, wholePx } from "./common.js";
import { wantGPU } from "./gpu.js";
import { GLYPH_GLSL, QUAD_VS, buildAtlas, compile, floatTex, gpuContext } from "./glyph-atlas.js";

export const reduced = !STILL && matchMedia("(prefers-reduced-motion: reduce)").matches;
const preview = params.has("preview");
export const f1 = (v) => v.toFixed(5);
export const smooth = (a, b, v) => {
  const t = Math.min(1, Math.max(0, (v - a) / (b - a)));
  return t * t * (3 - 2 * t);
};
const clamp01 = (v) => Math.min(1, Math.max(0, v));

// ---- noise, the same in JS and GLSL ----
export function vn(x, y, s) {
  const i = Math.floor(x), j = Math.floor(y);
  const fx = x - i, fy = y - j;
  const u = fx * fx * (3 - 2 * fx), v = fy * fy * (3 - 2 * fy);
  const a = hash(i, j, s), b = hash(i + 1, j, s), c = hash(i, j + 1, s), d = hash(i + 1, j + 1, s);
  return a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v;
}
// the same with a smoother blend between lattice points (no jump in curvature
// at the lattice lines: lines warped by plain vn turned with visible corners)
export function vnq(x, y, s) {
  const i = Math.floor(x), j = Math.floor(y);
  const fx = x - i, fy = y - j;
  const u = fx * fx * fx * (fx * (fx * 6 - 15) + 10), v = fy * fy * fy * (fy * (fy * 6 - 15) + 10);
  const a = hash(i, j, s), b = hash(i + 1, j, s), c = hash(i, j + 1, s), d = hash(i + 1, j + 1, s);
  return a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v;
}
export const NOISE_GLSL = `
float hash3(int x, int y, int z) { // common.js hash()
  uint h = uint(x) * 374761393u + uint(y) * 668265263u + uint(z) * 2147483647u;
  h = (h ^ (h >> 13u)) * 1274126177u;
  h = h ^ (h >> 16u);
  return float(h) / 4294967296.0;
}
float vn(float x, float y, int s) {
  int i = int(floor(x)), j = int(floor(y));
  float fx = x - floor(x), fy = y - floor(y);
  float u = fx * fx * (3.0 - 2.0 * fx), v = fy * fy * (3.0 - 2.0 * fy);
  float a = hash3(i, j, s), b = hash3(i + 1, j, s), c = hash3(i, j + 1, s), d = hash3(i + 1, j + 1, s);
  return a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v;
}
float vnq(float x, float y, int s) {
  int i = int(floor(x)), j = int(floor(y));
  float fx = x - floor(x), fy = y - floor(y);
  float u = fx * fx * fx * (fx * (fx * 6.0 - 15.0) + 10.0), v = fy * fy * fy * (fy * (fy * 6.0 - 15.0) + 10.0);
  float a = hash3(i, j, s), b = hash3(i + 1, j, s), c = hash3(i, j + 1, s), d = hash3(i + 1, j + 1, s);
  return a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v;
}`;

// ---- characters ----
// . faint, - / | \ along the lines, = where the light is bright and runs flat
const RAMP = ".-/|\\=";
// Every lit cell gets a stroke along the lines, however faint (owner: "denser and
// smaller characters", the first version read as symbols over coloured blobs).
// No level of dots: a field of faint dots read as a grid.
const E_DOT = 0.035, E_BRIGHT = 0.95;
// Between two characters' angles the cells mix both, more of one or the other
// as the angle turns (jit: the cell's own dice, -0.5..0.5, spread over JITTER
// degrees): a hard switch from / to - drew an edge across every bend (owner).
const JITTER = 22;
// the dice: an even pattern over the cells (a random one made speckle), exact in JS and GLSL
const angleDice = (c, r) => ((c * 3 + r * 5) & 7) / 8 - 0.4375;
// which of RAMP for character light g and lines running (dx, dy), or -1
function slotFor(g, dx, dy, jit) {
  if (g < E_DOT) return -1;
  if (dx * dx + dy * dy < 1e-8) return 0;
  const a = Math.atan2(Math.abs(dy) * 0.75, Math.abs(dx)) * 57.29578 + jit * JITTER; // cells are taller than wide
  if (a < 22) return g > E_BRIGHT ? 5 : 1;
  if (a > 68) return 3;
  return dx * dy < 0 ? 2 : 4;
}
const SLOT_GLSL = `
float slotFor(float g, vec2 d, float jit) {
  if (g < ${f1(E_DOT)}) return -1.0;
  if (dot(d, d) < 1e-8) return 0.0;
  float a = atan(abs(d.y) * 0.75, abs(d.x)) * 57.29578 + jit * ${f1(JITTER)};
  if (a < 22.0) return g > ${f1(E_BRIGHT)} ? 5.0 : 1.0;
  if (a > 68.0) return 3.0;
  return d.x * d.y < 0.0 ? 2.0 : 4.0;
}`;

// the wash is softened over the cells round it (binomial 5 x 5)
const BLUR = [1 / 16, 4 / 16, 6 / 16, 4 / 16, 1 / 16];

export function startSheen(scene) {
  const LOOK = scene.look;
  // level strokes: true = "=" where bright, "-" elsewhere (a step in ink where they meet); false = always "-"; "always" = always "="
  const EQ = LOOK.eq ?? true;
  const JSCALE = (LOOK.jitter ?? JITTER) / JITTER; // degrees over which two characters mix at a turn
  const WHITE = LOOK.white ?? 0.6; // how fast the brightest characters turn white
  const DICE = LOOK.dice ?? 0.4; // how much a cell's brightness varies by chance (grain)
  // a scene may ask for characters by brightness (a ramp, faintest first) instead of strokes along its lines
  const CHARS = LOOK.ramp ?? RAMP, NR = CHARS.length, BY_TONE = !!LOOK.ramp;
  const toneOf = (g) => 1 - Math.exp(-1.7 * g);
  // which of the ramp for character light g (h: the cell's dice, 0..1), or -1: faint light breaks up into specks
  const toneSlot = (g, h) => {
    const v = toneOf(g);
    return g < 0.02 || (v < 0.16 && h > (v / 0.16) ** 1.3) ? -1 : Math.min(NR - 1, Math.floor(v ** 0.85 * NR));
  };
  // a cell's character light: its own light, plus how far it stands above the light round it
  const glyphLight = (Y, avg, dice) => (Math.max(Y - LOOK.lift * avg - LOOK.t0, 0) * LOOK.gain + LOOK.base * Y) * dice;

  let dims = null;
  let cells = null;
  let nowT = 20;

  // ---- the CPU renderer's cells ----
  function layoutCells() {
    const n = dims.cols * dims.rows;
    cells = { y: new Float32Array(n), dir: new Float32Array(n * 2), dice: new Float32Array(n), wash: new Float32Array(n * 4), soft: new Float32Array(n * 4), col: new Float32Array(n * 3) };
  }
  const o = [0, 0, 0], d = [0, 0];
  function compute() {
    const { cols, rows, cw, ch, H } = dims, C = cells;
    const pix = [cw / H, ch / H];
    scene.cpuFrame?.(dims);
    for (let r = 0; r < rows; r++)
      for (let c = 0; c < cols; c++) {
        const i = r * cols + c;
        scene.light(((c + 0.5) * cw) / H, ((r + 0.5) * ch) / H, pix, o, d, c, r);
        const m = Math.max(o[0], o[1], o[2], 1e-3);
        const Y = BY_TONE ? Math.max(o[0], o[1], o[2]) : 0.3 * o[0] + 0.59 * o[1] + 0.11 * o[2]; // a ramp goes by the light's strength, whatever its colour
        C.y[i] = Y;
        const dl = Math.hypot(d[0], d[1]);
        C.dir[i * 2] = dl > 1e-9 ? d[0] / dl : 0;
        C.dir[i * 2 + 1] = dl > 1e-9 ? d[1] / dl : 0;
        C.dice[i] = 1 - DICE / 2 + DICE * hash(c, r, 8);
        const j = i * 4;
        C.wash[j] = LOOK.wash * (1 - Math.exp(-LOOK.wexp * o[0])) ** LOOK.wpow;
        C.wash[j + 1] = LOOK.wash * (1 - Math.exp(-LOOK.wexp * o[1])) ** LOOK.wpow;
        C.wash[j + 2] = LOOK.wash * (1 - Math.exp(-LOOK.wexp * o[2])) ** LOOK.wpow;
        C.wash[j + 3] = Y;
        C.col[i * 3] = o[0] / m;
        C.col[i * 3 + 1] = o[1] / m;
        C.col[i * 3 + 2] = o[2] / m;
      }
  }
  function soften() {
    const { cols, rows } = dims, Wa = cells.wash, S = cells.soft;
    for (let r = 0; r < rows; r++)
      for (let c = 0; c < cols; c++) {
        let a = 0, b = 0, e = 0, f = 0;
        for (let dy = -2; dy <= 2; dy++) {
          const rr = Math.min(rows - 1, Math.max(0, r + dy)), wy = BLUR[dy + 2];
          for (let dx = -2; dx <= 2; dx++) {
            const j = (rr * cols + Math.min(cols - 1, Math.max(0, c + dx))) * 4, w = wy * BLUR[dx + 2];
            a += Wa[j] * w;
            b += Wa[j + 1] * w;
            e += Wa[j + 2] * w;
            f += Wa[j + 3] * w;
          }
        }
        const j = (r * cols + c) * 4;
        S[j] = a;
        S[j + 1] = b;
        S[j + 2] = e;
        S[j + 3] = f;
      }
  }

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
uniform float uT, uA;
layout(location = 0) out vec4 o0; // the cell's light (luminance), the way the lines run, its angle dice
layout(location = 1) out vec4 o1; // the wash, the cell's light (softened next)
layout(location = 2) out vec4 o2; // the light's colour, the cell's dice
${NOISE_GLSL}
${scene.glsl}
void main() {
  ivec2 c = ivec2(gl_FragCoord.xy); // texel row r is the screen's row r from the top, as the screen pass reads it
  vec2 P = (vec2(c) + 0.5) * uCell / uRes.y;
  vec2 dir;
  vec3 o = cellLight(P, uCell / uRes.y, dir);
  float Y = ${BY_TONE ? "max(o.r, max(o.g, o.b))" : "dot(o, vec3(0.3, 0.59, 0.11))"};
  float dl = length(dir);
  o0 = vec4(Y, dl > 1e-9 ? dir / dl : vec2(0.0), ${BY_TONE ? "hash3(c.x, c.y, 11)" : "float((c.x * 3 + c.y * 5) & 7) / 8.0 - 0.4375"});
  o1 = vec4(${f1(LOOK.wash)} * pow(1.0 - exp(-${f1(LOOK.wexp)} * o), vec3(${f1(LOOK.wpow)})), Y);
  o2 = vec4(o / max(max(o.r, max(o.g, o.b)), 1e-3), ${f1(1 - DICE / 2)} + ${f1(DICE)} * hash3(c.x, c.y, 8));
}`;
  const SCREEN_FS = `#version 300 es
precision highp float;
uniform sampler2D uL0, uL1, uL2;
uniform vec2 uCell;
uniform float uDpr, uCanvasH;
out vec4 o;
${GLYPH_GLSL}
${SLOT_GLSL}
void main() {
  vec2 css = vec2(gl_FragCoord.x, uCanvasH - gl_FragCoord.y) / uDpr;
  ivec2 size = textureSize(uL0, 0);
  ivec2 c = clamp(ivec2(floor(css / uCell)), ivec2(0), size - 1);
  // behind the characters: the cells' wash, blended smoothly
  vec3 col = texture(uL1, css / (uCell * vec2(size))).rgb;
  vec4 here = texelFetch(uL0, c, 0), rgbDice = texelFetch(uL2, c, 0);
  float g = (max(here.x - ${f1(LOOK.lift)} * texelFetch(uL1, c, 0).a - ${f1(LOOK.t0)}, 0.0) * ${f1(LOOK.gain)} + ${f1(LOOK.base)} * here.x) * rgbDice.a;
${BY_TONE ? `
  float v = 1.0 - exp(-1.7 * g);
  float slot = g < 0.02 || (v < 0.16 && here.w > pow(v / 0.16, 1.3)) ? -1.0 : min(${f1(NR - 1)}, floor(pow(v, 0.85) * ${f1(NR)}));
  if (slot >= 0.0) {
    vec3 ink = rgbDice.rgb * min(1.0, 0.1 + 1.05 * pow(v, 1.5));
    ink = mix(ink, vec3(1.0), 0.35 * smoothstep(0.75, 1.0, v));` : `
  float slot = slotFor(${EQ === "always" ? `(g < ${f1(E_DOT)} ? g : 1.0)` : EQ ? "g" : "min(g, 0.9)"}, here.yz, here.w * ${f1(JSCALE)});
  if (slot >= 0.0) {
    vec3 ink = rgbDice.rgb * (0.1 + 0.9 * clamp(g * 0.9, 0.0, 1.0));
    ink = mix(ink, vec3(1.0), clamp((g - 1.2) * ${f1(WHITE)}, 0.0, 0.85));`}
    vec3 q = clamp(floor(ink * 255.0 + 0.5), 0.0, 255.0); // whole bytes, like the CPU's (steps of 6 made dim colours jump in hue)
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
      console.warn(`afterglow: GPU ${scene.debug} unavailable, using the CPU:`, e.message);
      return null;
    }
    const vao = gl.createVertexArray();
    const atlas = gl.createTexture();
    let g = null;
    return {
      resize() {
        const { dpr, cw, ch, cols, rows, fontPx, font } = dims;
        if (g) g.tex.forEach((t) => gl.deleteTexture(t)), gl.deleteTexture(g.soft), gl.deleteFramebuffer(g.fbo), gl.deleteFramebuffer(g.sfbo);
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
        g = { tex, fbo, soft, sfbo, ...buildAtlas(gl, atlas, CHARS, { cw, ch, dpr, fontPx, font }) };
      },
      draw(t) {
        if (!g) return;
        const { W, H, cw, ch, cols, rows, dpr } = dims;
        gl.bindVertexArray(vao);
        for (let i = 0; i < 4; i++) {
          gl.activeTexture(gl.TEXTURE0 + i);
          gl.bindTexture(gl.TEXTURE_2D, null);
        }
        // 1. every cell's light
        gl.bindFramebuffer(gl.FRAMEBUFFER, g.fbo);
        gl.viewport(0, 0, cols, rows);
        gl.useProgram(light.p);
        gl.uniform2f(light.u.uCell, cw, ch);
        gl.uniform2f(light.u.uRes, W, H);
        gl.uniform1f(light.u.uT, t);
        gl.uniform1f(light.u.uA, W / H);
        scene.bind(gl, light.u, dims);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
        // 2. the wash softened
        gl.bindFramebuffer(gl.FRAMEBUFFER, g.sfbo);
        gl.useProgram(blur.p);
        gl.activeTexture(gl.TEXTURE0);
        gl.bindTexture(gl.TEXTURE_2D, g.tex[1]);
        gl.uniform1i(blur.u.uW, 0);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
        // 3. characters and wash to the screen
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
    // The characters: tens of thousands a frame, far too many for fillText, so
    // each glyph is drawn once into a mask (its coverage per device pixel) and
    // copied into one picture the size of the canvas, which is then added on
    const layer = document.createElement("canvas");
    const lctx = layer.getContext("2d");
    let limg = null, masks = [], mw = 0, mh = 0;
    // drawn the way the GPU's glyph atlas is (glyph-atlas.js: light on black, one
    // row per brightness level, since Chrome thins dim text), so both renderers
    // put down the same ink
    const LEVELS = 16;
    function makeMasks() {
      const { dpr, cw, ch, fontPx, font } = dims;
      mw = Math.round(cw * dpr);
      mh = Math.round(ch * dpr);
      const sw = Math.ceil(cw * dpr) + 1, sh = Math.ceil(ch * dpr) + 1;
      const m = document.createElement("canvas");
      m.width = sw * NR;
      m.height = sh * LEVELS;
      const mx = m.getContext("2d", { alpha: false, willReadFrequently: true });
      mx.fillStyle = "rgb(0,0,0)";
      mx.fillRect(0, 0, m.width, m.height);
      mx.font = font.replace(/[d.]+px/, `${fontPx * dpr}px`);
      mx.textBaseline = "top";
      masks = [];
      for (let level = 0; level < LEVELS; level++) {
        const v = Math.round(((level + 0.5) / LEVELS) * 255);
        mx.fillStyle = `rgb(${v},${v},${v})`;
        [...CHARS].forEach((chr, i) => mx.fillText(chr, i * sw, level * sh));
      }
      const d = mx.getImageData(0, 0, m.width, m.height).data;
      for (let level = 0; level < LEVELS; level++) {
        const v = Math.round(((level + 0.5) / LEVELS) * 255);
        for (let i = 0; i < NR; i++) {
          const mask = new Uint8Array(mw * mh);
          for (let y = 0; y < mh; y++)
            for (let x = 0; x < mw; x++) mask[y * mw + x] = Math.min(255, (d[((level * sh + y) * m.width + i * sw + x) * 4] / v) * 255);
          masks.push(mask);
        }
      }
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
        layer.width = canvas.width;
        layer.height = canvas.height;
        limg = lctx.createImageData(layer.width, layer.height);
        makeMasks();
        layoutCells();
      },
      draw() {
        if (!cells) return;
        const { cw, ch, cols, rows } = dims, n = cols * rows, C = cells;
        compute();
        soften();
        ctx.globalCompositeOperation = "source-over";
        for (let i = 0; i < n; i++) {
          img.data[i * 4] = Math.min(255, C.soft[i * 4] * 255);
          img.data[i * 4 + 1] = Math.min(255, C.soft[i * 4 + 1] * 255);
          img.data[i * 4 + 2] = Math.min(255, C.soft[i * 4 + 2] * 255);
        }
        sctx.putImageData(img, 0, 0);
        ctx.imageSmoothingEnabled = true;
        ctx.imageSmoothingQuality = "low"; // plain blending between cells, like the GPU's
        ctx.drawImage(small, 0, 0, cols * cw, rows * ch);
        ctx.globalCompositeOperation = "lighter"; // characters add their light to the wash
        const L = limg.data, lw = layer.width, lh = layer.height;
        L.fill(0);
        for (let r = 0; r < rows; r++)
          for (let c = 0; c < cols; c++) {
            const i = r * cols + c, g = glyphLight(C.y[i], C.soft[i * 4 + 3], C.dice[i]);
            const slot = BY_TONE ? toneSlot(g, hash(c, r, 11)) : slotFor(EQ === "always" ? (g < E_DOT ? g : 1) : EQ ? g : Math.min(g, 0.9), C.dir[i * 2], C.dir[i * 2 + 1], angleDice(c, r) * JSCALE);
            if (slot < 0) continue;
            const v = toneOf(g), j = i * 3;
            const k = BY_TONE ? Math.min(1, 0.1 + 1.05 * v ** 1.5) : 0.1 + 0.9 * clamp01(g * 0.9), wh = BY_TONE ? 0.35 * smooth(0.75, 1, v) : Math.min(0.85, Math.max(0, (g - 1.2) * WHITE));
            const q = (v) => Math.max(0, Math.min(255, Math.round((v * k + (1 - v * k) * wh) * 255)));
            const R = q(C.col[j]), G = q(C.col[j + 1]), B = q(C.col[j + 2]);
            const lvl = Math.min(LEVELS - 1, Math.floor(((0.2126 * R + 0.7152 * G + 0.0722 * B) / 255) * LEVELS));
            const M = masks[lvl * NR + slot], x0 = c * mw, y0 = r * mh;
            const xn = Math.min(mw, lw - x0), yn = Math.min(mh, lh - y0);
            for (let py = 0; py < yn; py++)
              for (let px = 0, p = ((y0 + py) * lw + x0) * 4, m = py * mw; px < xn; px++, p += 4, m++) {
                const al = M[m];
                if (!al) continue;
                L[p] = R;
                L[p + 1] = G;
                L[p + 2] = B;
                L[p + 3] = al;
              }
          }
        lctx.putImageData(limg, 0, 0);
        ctx.setTransform(1, 0, 0, 1, 0, 0);
        ctx.drawImage(layer, 0, 0);
        ctx.setTransform(dims.dpr, 0, 0, dims.dpr, 0, 0);
        ctx.globalCompositeOperation = "source-over";
      },
    };
  }

  // ---- the page ----
  function newCanvas() {
    const c = document.createElement("canvas");
    c.className = "canvas-wall";
    c.setAttribute("role", "img");
    c.setAttribute("aria-label", scene.label);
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
      console.warn(`afterglow: GPU context lost, switching ${scene.debug} to the CPU`);
      useCPU();
      resize();
      render(performance.now());
    });
  } else useCPU();

  const measure = document.createElement("canvas").getContext("2d");
  function resize() {
    const dpr = STILL ? 1 : devicePixelRatio || 1; // stills are exactly the size asked for
    const W = innerWidth, H = innerHeight;
    canvas.width = Math.round(W * dpr);
    canvas.height = Math.round(H * dpr);
    // small, dense characters (about 150 rows a screen, like sakura): the picture
    // is made of them, the wash only a faint glow behind
    const fontPx = Math.max(6, Math.min(10, H / 150));
    const font = `700 ${fontPx}px "JetBrains Mono", ui-monospace, Menlo, Consolas, monospace`;
    measure.font = font;
    const cw = wholePx(measure.measureText("M").width, dpr), ch = wholePx(fontPx * 1.02, dpr);
    dims = { W, H, A: W / H, dpr, cw, ch, cols: Math.ceil(W / cw), rows: Math.ceil(H / ch), fontPx, font };
    scene.layout?.(dims);
    R.resize();
  }

  const start = performance.now();
  let lastMs = 0;
  function render(now) {
    nowT = STILL ? STILL_AT : reduced ? 20 : (now - start) / 1000 + 20;
    const t0 = performance.now();
    scene.frame(nowT, dims);
    R.draw(nowT);
    lastMs = performance.now() - t0;
  }

  if (params.has("debug")) {
    window[`__${scene.debug}`] = () => ({ renderer: document.documentElement.dataset.renderer, cells: dims.cols * dims.rows, cols: dims.cols, rows: dims.rows, frameMs: +lastMs.toFixed(2), t: +nowT.toFixed(2), ...(scene.state?.() ?? {}) });
    window[`__${scene.debug}Step`] = (t) => {
      scene.frame(t, dims);
      R.draw(t);
    };
  }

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
    document.fonts?.ready.then(() => {
      resize();
      render(performance.now());
    });
    // ?fps lowers the rate (Settings → performance), never raises it. The CPU
    // version does the scene maths in JS, so it runs slower
    const rate = document.documentElement.dataset.renderer === "gpu" ? 20 : 10;
    paceFrames(reduced ? 1 : preview ? 8 : Math.min(rate, num("fps", rate, 10, 60)), render);
  }
}
