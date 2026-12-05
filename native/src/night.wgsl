// The night-scene renderer (src/wallpapers/scene-gl.js): a scene's light once
// per character cell, then each cell's light turned into a character and a
// colour (nightscene.js ink()).
//
// Before this file come four constants from night.rs:
//   DIRECT  the scene picks glyph and colour itself: light.a is the glyph's slot + 1 (0 blank)
//   BYTES   ...and that texture holds bytes (a grid laid out on the CPU), so a is slot / 255
//   SOFT    direct scenes: blur the characters a touch up and down as well
//   CRT     scanlines and a vignette
// After it, for scenes with a light pass, the scene's own file with
//   fn sampleCell(P: vec2f, c: vec2i) -> vec4f     P in screen heights

struct U {
  cell: vec2f, // one character cell, CSS px
  res: vec2f, // the picture, CSS px
  t: f32,
  flash: f32,
  n: f32,
  dpr: f32,
  atlas: vec2f, // px per glyph slot in the atlas
  ink: vec2f,
  x: array<vec4f, 96>, // the scene's own numbers
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var light: texture_2d<f32>;
@group(0) @binding(2) var atlas: texture_2d<f32>;

fn glyphInk(slot: f32, q: vec3f, loc: vec2f) -> f32 {
  return glyphCover(textureLoad(atlas, vec2i(i32(slot * u.atlas.x + loc.x), i32(loc.y)), 0).r, q, u.ink);
}
// a direct scene's glyph, softened sideways: without it every narrow glyph
// leaves a hard black column beside it (vertical lines through the picture)
fn softInk(slot: f32, q: vec3f, loc: vec2f) -> f32 {
  return 0.5 * glyphInk(slot, q, loc) + 0.25 * glyphInk(slot, q, vec2f(clamp(loc.x - 1.0, 0.0, u.atlas.x - 1.0), loc.y)) + 0.25 * glyphInk(slot, q, vec2f(clamp(loc.x + 1.0, 0.0, u.atlas.x - 1.0), loc.y));
}

fn cellColour(css: vec2f) -> vec3f {
  let cell = vec2i(floor(css / u.cell));
  let size = vec2i(textureDimensions(light));
  if (cell.x >= size.x || cell.y >= size.y) {
    return vec3f(0.0);
  }
  let tx = textureLoad(light, cell, 0);
  let col = tx.rgb;
  let loc = (css - vec2f(cell) * u.cell) * u.dpr;
  if (DIRECT) {
    var a = tx.a;
    if (BYTES) {
      a = a * 255.0;
    }
    if (a < 0.5) {
      return vec3f(0.0);
    }
    let q = floor(clamp(col, vec3f(0.0), vec3f(1.0)) * 255.0 + 0.5) / 255.0;
    let g = floor(a + 0.5) - 1.0;
    var ink = softInk(g, q, loc);
    // and up and down for filled scenes made of short characters (silk), whose
    // empty tops and bottoms line up into black stripes across the picture
    if (SOFT) {
      ink = 0.5 * ink + 0.25 * softInk(g, q, vec2f(loc.x, max(loc.y - 1.0, 0.0))) + 0.25 * softInk(g, q, vec2f(loc.x, min(loc.y + 1.0, u.atlas.y - 1.0)));
    }
    return q * ink;
  }
  let L = 0.3 * col.r + 0.59 * col.g + 0.11 * col.b;
  let T = 1.0 - exp(-L * 2.2);
  // the cut-off for blank cells is dithered, so fading light ends in scattered dots
  if (T < 0.045 + 0.06 * hash3(cell.x, cell.y, 5)) {
    return vec3f(0.0);
  }
  let top = max(max(col.r, col.g), max(col.b, 1e-4));
  let f = 0.3 + 0.85 * T;
  let hot = max(0.0, T - 0.8) * 2.5; // brightest spots run towards white
  var c = (col / top) * 255.0 * f;
  c = c + (vec3f(255.0) - c) * hot * 0.6;
  c = clamp(floor(c / 6.0 + 0.5) * 6.0, vec3f(0.0), vec3f(255.0)) / 255.0; // colours quantised to 6s
  let g = clamp(floor(T * 11.0 + 0.5), 1.0, 11.0) - 1.0;
  return c * glyphInk(g, c, loc);
}

@fragment
fn fs_glyph(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let css = pos.xy / u.dpr;
  var o = cellColour(css);
  if (CRT) {
    // every third CSS pixel row darkened, the corners darkened
    if (floor(css.y) % 3.0 == 2.0) {
      o *= 0.74;
    }
    let d = length((css - 0.5 * u.res) / (0.70710678 * u.res)); // 1 at the corners
    o *= 1.0 - 0.6 * clamp((d - 0.55) / 0.45, 0.0, 1.0);
  }
  return vec4f(o, 1.0);
}
