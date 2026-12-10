// The world map's picture (after common.wgsl and night.wgsl, for its block of
// numbers, the cells' texture and the glyph atlas): the characters the scene
// laid out over a soft glow, and a point of light with a halo on the biggest cities.
//
//   u.x[0]       the halos' colour, and how many there are
//   u.x[1...]    each halo: where (CSS px), its radius, its strength

// the glow, one texel a character cell: its light, and in alpha how much of
// a halo the cell lets through (the land all of it, the sea a tenth)
@group(0) @binding(3) var glow: texture_2d<f32>;

// A cell's character in its colour: the cells hold red, green, blue and the
// glyph's slot + 1 as bytes (0 blank). Drawn crisp: the map is fine specks,
// and night.wgsl's sideways softening smears them into rows.
fn mapCell(css: vec2f) -> vec3f {
  let cell = vec2i(floor(css / u.cell));
  let size = vec2i(textureDimensions(light));
  if (cell.x >= size.x || cell.y >= size.y) {
    return vec3f(0.0);
  }
  let tx = textureLoad(light, cell, 0);
  let slot = floor(tx.a * 255.0 + 0.5);
  if (slot < 0.5) {
    return vec3f(0.0);
  }
  return tx.rgb * glyphInk(slot - 1.0, tx.rgb, (css - vec2f(cell) * u.cell) * u.dpr);
}

// The glow at a point of the screen, blended between the four cells round it
// (by hand: these textures have no blending of their own)
fn glowAt(css: vec2f) -> vec4f {
  let last = vec2i(textureDimensions(glow)) - 1;
  let p = css / u.cell - 0.5;
  let f = p - floor(p);
  let a = clamp(vec2i(floor(p)), vec2i(0), last);
  let b = clamp(vec2i(floor(p)) + 1, vec2i(0), last);
  let top = mix(textureLoad(glow, a, 0), textureLoad(glow, vec2i(b.x, a.y), 0), f.x);
  let low = mix(textureLoad(glow, vec2i(a.x, b.y), 0), textureLoad(glow, b, 0), f.x);
  return mix(top, low, f.y);
}

// A city's halo at d of its radius from the middle: white at the centre,
// then the land's colour, fading out
fn halo(d: f32, land: vec3f) -> vec3f {
  if (d < 0.08) {
    return vec3f(mix(1.0, 0.75, d / 0.08));
  }
  if (d < 0.22) {
    let f = (d - 0.08) / 0.14;
    return mix(vec3f(1.0), land, f) * mix(0.75, 0.32, f);
  }
  if (d < 0.55) {
    return land * mix(0.32, 0.08, (d - 0.22) / 0.33);
  }
  return land * mix(0.08, 0.0, (d - 0.55) / 0.45);
}

@fragment
fn fs_map(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let css = pos.xy / u.dpr;
  let g = glowAt(css);
  var o = mapCell(css) + g.rgb;
  let n = i32(u.x[0].a);
  for (var k = 1; k <= n; k++) {
    let city = u.x[k];
    let d = distance(css, city.xy) / city.z;
    if (d < 1.0) {
      o += halo(d, u.x[0].rgb) * city.a * g.a;
    }
  }
  return vec4f(o, 1.0);
}
