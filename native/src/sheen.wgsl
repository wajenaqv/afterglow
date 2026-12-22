// The sheen renderer, ported from src/wallpapers/sheen.js (WebGL2 GLSL) to WGSL.
// Three passes, the scene maths once per character cell:
//   light  -> three cell-sized textures (light + line direction, wash, colour)
//   blur   -> the wash softened over 5 x 5 cells
//   screen -> the wash blended between cells, plus a character in each lit cell
// A scene's file (scenes/*.wgsl) is added to this one. It gives
//   fn cellLight(P: vec2f, pix: vec2f, c: vec2i) -> Cell     one cell's light
// and the look: WASH WEXP WPOW LIFT T0 GAIN BASE WHITE DICE JSCALE, EQ (level
// strokes: 0 always "-", 1 "=" where bright, 2 always "="), BY_TONE (characters
// by brightness from a ramp instead of strokes) and NR (how many in the ramp).
// SPECKS: characters fainter than this thin out by chance (0: none do). DITHER: a grain
// under one step of brightness in the wash, so its dark shades don't show as bands.

struct U {
  cell: vec2f, // one character cell, px
  res: vec2f, // the picture, px
  t: f32,
  flash: f32,
  n: f32, // reactions in at / c
  dpr: f32,
  atlas: vec2f, // px per glyph slot in the atlas
  ink: vec2f, // a glyph's coverage is raised to a power: for black ink, for white ink
  p: array<vec4f, 8>, // the scene's own numbers (colours, geometry): see its .wgsl
  at: array<vec4f, 12>, // reactions: where and what kind, by the scene
  c: array<vec4f, 12>, // reactions: rgb, strength
};
@group(0) @binding(0) var<uniform> u: U;

struct Cell {
  light: vec3f,
  dir: vec2f, // the way the lines run, px
};
const E_DOT = 0.035;
const E_BRIGHT = 0.95;
const JITTER = 22.0;

// ---- pass 1: every cell's light ----
struct LightOut {
  @location(0) o0: vec4f, // light (luminance), the way the lines run, the angle dice
  @location(1) o1: vec4f, // the wash, the light (softened next)
  @location(2) o2: vec4f, // the light's colour, the cell's dice
};
@fragment
fn fs_light(@builtin(position) pos: vec4f) -> LightOut {
  let c = vec2i(pos.xy);
  let pix = u.cell / u.res.y;
  let P = (vec2f(c) + 0.5) * pix;
  let cl = cellLight(P, pix, c);
  let o = cl.light;
  var Y = dot(o, vec3f(0.3, 0.59, 0.11));
  var dice = f32((c.x * 3 + c.y * 5) & 7) / 8.0 - 0.4375; // the angle dice: an even pattern
  if (BY_TONE) {
    Y = max(o.r, max(o.g, o.b)); // a ramp goes by the light's strength, whatever its colour
    dice = hash3(c.x, c.y, 11);
  }
  let dl = length(cl.dir);
  var d = vec2f(0.0);
  if (dl > 1e-9) {
    d = cl.dir / dl;
  }
  var out: LightOut;
  out.o0 = vec4f(Y, d, dice);
  out.o1 = vec4f(WASH * pow(1.0 - exp(-WEXP * o), vec3f(WPOW)), Y);
  out.o2 = vec4f(o / max(max(o.r, max(o.g, o.b)), 1e-3), 1.0 - DICE / 2.0 + DICE * hash3(c.x, c.y, 8));
  return out;
}

// ---- pass 2: the wash softened (binomial 5 x 5) ----
@group(0) @binding(1) var blurIn: texture_2d<f32>;
@fragment
fn fs_blur(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let w = array<f32, 5>(0.0625, 0.25, 0.375, 0.25, 0.0625);
  let c = vec2i(pos.xy);
  let size = vec2i(textureDimensions(blurIn));
  var s = vec4f(0.0);
  for (var dy = -2; dy <= 2; dy++) {
    for (var dx = -2; dx <= 2; dx++) {
      s += w[dx + 2] * w[dy + 2] * textureLoad(blurIn, clamp(c + vec2i(dx, dy), vec2i(0), size - 1), 0);
    }
  }
  return s;
}

// ---- pass 3: wash and characters to the screen ----
@group(0) @binding(2) var L0: texture_2d<f32>;
@group(0) @binding(3) var soft: texture_2d<f32>;
@group(0) @binding(4) var L2: texture_2d<f32>;
@group(0) @binding(5) var atlas: texture_2d<f32>;
@group(0) @binding(6) var samp: sampler;

// which character for light g and lines running d: 0 . 1 - 2 / 3 | 4 \ 5 =
fn slotFor(g: f32, d: vec2f, jit: f32) -> f32 {
  if (g < E_DOT) {
    return -1.0;
  }
  if (dot(d, d) < 1e-8) {
    return 0.0;
  }
  let a = atan2(abs(d.y) * 0.75, abs(d.x)) * 57.29578 + jit * JITTER; // cells are taller than wide
  if (a < 22.0) {
    return select(1.0, 5.0, g > E_BRIGHT);
  }
  if (a > 68.0) {
    return 3.0;
  }
  return select(4.0, 2.0, d.x * d.y < 0.0);
}

@fragment
fn fs_screen(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let css = pos.xy / u.dpr;
  let size = vec2i(textureDimensions(L0));
  // behind the characters: the cells' wash, blended smoothly
  var col = textureSampleLevel(soft, samp, css / (u.cell * vec2f(size)), 0.0).rgb;
  if (DITHER) {
    let p = vec2i(pos.xy) & vec2i(63);
    col = max(col + (hash3(p.x, p.y, 21) - 0.5) / 128.0 * clamp(max(col.r, max(col.g, col.b)) / 0.03, 0.0, 1.0), vec3f(0.0));
  }
  let c = clamp(vec2i(floor(css / u.cell)), vec2i(0), size - 1);
  let here = textureLoad(L0, c, 0);
  let rgbDice = textureLoad(L2, c, 0);
  let g = (max(here.x - LIFT * textureLoad(soft, c, 0).a - T0, 0.0) * GAIN + BASE * here.x) * rgbDice.a;
  var slot = -1.0;
  var ink = vec3f(0.0);
  if (BY_TONE) {
    let v = 1.0 - exp(-1.7 * g);
    if (!(g < 0.02 || (v < 0.16 && here.w > pow(v / 0.16, 1.3)))) { // faint light breaks up into specks
      slot = min(NR - 1.0, floor(pow(v, 0.85) * NR));
    }
    ink = rgbDice.rgb * min(1.0, 0.1 + 1.05 * pow(v, 1.5));
    ink = mix(ink, vec3f(1.0), 0.35 * smoothstep(0.75, 1.0, v));
  } else {
    var ge = g;
    if (EQ == 2) {
      ge = select(1.0, g, g < E_DOT);
    } else if (EQ == 0) {
      ge = min(g, 0.9);
    }
    slot = slotFor(ge, here.yz, here.w * JSCALE);
    if (SPECKS > 0.0 && (rgbDice.a - 1.0 + DICE / 2.0) / DICE > smoothstep(0.0, max(SPECKS, 1e-3), g)) {
      slot = -1.0;
    }
    ink = rgbDice.rgb * (0.1 + 0.9 * clamp(g * 0.9, 0.0, 1.0));
    ink = mix(ink, vec3f(1.0), clamp((g - 1.2) * WHITE, 0.0, 0.85));
  }
  if (slot >= 0.0) {
    let q = clamp(floor(ink * 255.0 + 0.5), vec3f(0.0), vec3f(255.0)) / 255.0;
    let local = (css - vec2f(c) * u.cell) * u.dpr;
    let raw = textureLoad(atlas, vec2i(i32(slot * u.atlas.x + local.x), i32(local.y)), 0).r;
    let cover = glyphCover(raw, q, u.ink);
    col += q * cover;
  }
  return vec4f(col, 1.0);
}
