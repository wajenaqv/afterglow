// Points of light that add up (src/wallpapers/points-gl.js), for the attractor
// and silk. Every vertex is a point the scene's vertex shader places and
// colours; its light is added into a texture with one texel per character cell.
// A scene's file follows with
//   @vertex fn vs_point(@builtin(vertex_index) vi: u32) -> PV

struct PU {
  // x[0]: a cell's width and height in screen heights, columns, rows; the rest are the scene's
  x: array<vec4f, 32>,
};
@group(0) @binding(0) var<uniform> pu: PU;

struct PV {
  @builtin(position) pos: vec4f,
  @location(0) col: vec3f,
};

// the middle of the cell a place on the screen (in heights) falls in; off the picture: nowhere
fn cellPos(s: vec2f) -> vec4f {
  let c = floor(s / pu.x[0].xy);
  let grid = pu.x[0].zw;
  if (c.x < 0.0 || c.y < 0.0 || c.x >= grid.x || c.y >= grid.y) {
    return vec4f(2.0, 2.0, 0.0, 1.0);
  }
  return vec4f((c.x + 0.5) / grid.x * 2.0 - 1.0, 1.0 - (c.y + 0.5) / grid.y * 2.0, 0.0, 1.0);
}

@fragment
fn fs_point(v: PV) -> @location(0) vec4f {
  return vec4f(v.col, 1.0);
}
