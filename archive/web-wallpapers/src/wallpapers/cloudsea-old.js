// Cloud sea, the first look (?look=old): every cell a coloured shade
// character whose size follows the light and whose colour carries it, through
// the night-scene renderer. Kept for comparison with the glow look
// (cloudsea-glow.js); the owner found it "more like pixel art". Also ?smooth: a
// plain image of the same light, for judging the lighting.
//
// The scene's maths is cloudsea-light.js.

import { params } from "./common.js";
import { setPalette, startScene, reduced, BG } from "./nightscene.js";
import { seaLight, SEA_GLSL, bindSea, REACT, f1 } from "./cloudsea-light.js";

// ---- smooth mock (?smooth): a plain image of the same light ----
function smooth() {
  const canvas = document.createElement("canvas");
  Object.assign(canvas.style, { position: "fixed", inset: "0", width: "100vw", height: "100vh" });
  document.body.append(canvas);
  document.body.style.background = "#000";
  const ctx = canvas.getContext("2d");
  const o = [0, 0, 0];
  let last = 0;
  const draw = (now) => {
    requestAnimationFrame(draw);
    if (now - last < 150) return;
    last = now;
    const w = Math.max(2, Math.floor(innerWidth / 5)), h = Math.max(2, Math.floor(innerHeight / 5));
    if (canvas.width !== w) {
      canvas.width = w;
      canvas.height = h;
    }
    const img = ctx.createImageData(w, h);
    const A = w / h, t = now / 1000 + 20;
    REACT.now = t;
    for (let j = 0; j < h; j++)
      for (let i = 0; i < w; i++) {
        seaLight((i / w) * A, j / h, A, t, o, 1 / h);
        const p = (j * w + i) * 4;
        for (let k = 0; k < 3; k++) img.data[p + k] = 255 * (1 - Math.exp(-1.3 * o[k]));
        img.data[p + 3] = 255;
      }
    ctx.putImageData(img, 0, 0);
  };
  requestAnimationFrame(draw);
}

// ---- characters ----
// Three shade glyphs, picked by plain tone bands (no dither: it turned to
// speckle), blank below MIN_TONE so dim light is clean black, and the colour
// carries the tone smoothly, each channel tone-mapped so hues stay varied.
// Plain ASCII symbols by default (more steps, since a symbol holds less tone
// than a block); ?glyphs=blocks draws the shade blocks ░▒▓ instead.
const GLYPHS = {
  blocks: { chars: " ░▒▓", edges: [0.14, 0.28, 0.5] },
  ascii: { chars: " .:-=+*#%@", edges: [0.14, 0.19, 0.25, 0.32, 0.4, 0.5, 0.62, 0.75, 0.88] },
};
const GLYPH = GLYPHS[params.get("glyphs")] ?? GLYPHS.ascii;
const SHADES = GLYPH.chars;
const EDGES = GLYPH.edges;
const GAIN = 1; // dim on purpose
const EXPOSURE = 2.2 * 1.1;
let dims = null;
let nowT = 20;
const out = [0, 0, 0];
const chan = (v) => Math.round((1 - Math.exp(-4.5 * v * v - 0.6 * v)) * 15) * 17;
function sample(X, Y, t, cell) {
  const cw = dims.cw / dims.H, ch = dims.ch / dims.H;
  seaLight((cell[0] + 0.5) * cw, (cell[1] + 0.5) * ch, dims.A, t, out, cw);
  out[0] *= GAIN;
  out[1] *= GAIN;
  out[2] *= GAIN;
  const T = 1 - Math.exp(-EXPOSURE * (0.3 * out[0] + 0.59 * out[1] + 0.11 * out[2]));
  let step = 0;
  for (const e of EDGES) if (T >= e) step++;
  return [out, SHADES[step], `rgb(${chan(out[0])},${chan(out[1])},${chan(out[2])})`];
}

// ---- the GPU renderer: the same maths in GLSL ----
const GLSL = `
uniform vec3 uStart;
${SEA_GLSL}
vec4 sampleCell4(vec2 P) {
  vec2 cs = uCell / uH;
  ivec2 cell = ivec2(floor(P / cs));
  vec2 C = (vec2(cell) + 0.5) * cs;
  vec3 col = seaLight(C.x, C.y, cs.x) * ${f1(GAIN)};
  float T = 1.0 - exp(-${f1(EXPOSURE)} * dot(col, vec3(0.3, 0.59, 0.11)));
  const float EDGES[${EDGES.length}] = float[${EDGES.length}](${EDGES.map(f1).join(", ")});
  float shade = 0.0;
  for (int i = 0; i < ${EDGES.length}; i++) if (T >= EDGES[i]) shade += 1.0;
  if (shade < 0.5) return vec4(0.0);
  vec3 q = floor((1.0 - exp(-4.5 * col * col - 0.6 * col)) * 15.0 + 0.5) * 17.0;
  return vec4(q / 255.0, shade);
}`;
const gpu = {
  glsl: GLSL,
  ramp: SHADES.slice(1),
  bind(gl, u) {
    if (!dims) return;
    bindSea(gl, u, nowT, dims.A, true);
    gl.uniform3f(u.uStart, BG[0] / 255, BG[1] / 255, BG[2] / 255);
  },
};

if (params.has("smooth")) smooth();
else {
  setPalette();
  startScene({
    label: "A sea of cloud seen from above after sunset: a band of glow along the horizon and rolling swells of cloud, their crests lit from behind, drawn in glowing coloured characters.",
    fps: 20,
    fontPx: (H) => Math.max(6, Math.min(10, H / 110)),
    layout: (d) => (dims = d),
    frame: (t) => {
      nowT = reduced ? 20 : t;
      REACT.now = nowT;
    },
    sample: (X, Y, t, cell) => sample(X, Y, reduced ? 20 : t, cell),
    gpu,
  });
}
