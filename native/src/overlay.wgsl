// Pictures laid over the wallpaper (overlay/quads.rs): each is a rectangle
// showing a texture, faded by an alpha. The pictures hold colour times alpha.

@group(0) @binding(0) var pic: texture_2d<f32>;
@group(0) @binding(1) var smooth_: sampler;

struct Quad {
  @builtin(position) pos: vec4f,
  @location(0) uv: vec2f,
  @location(1) tint: vec4f,
}

// box: left, top, right, bottom in clip space; tint: colour and alpha to multiply by
@vertex
fn vs_quad(@builtin(vertex_index) i: u32, @location(0) box: vec4f, @location(1) tint: vec4f) -> Quad {
  let u = vec2f(f32(i & 1u), f32(i >> 1u));
  var o: Quad;
  o.pos = vec4f(mix(box.x, box.z, u.x), mix(box.y, box.w, u.y), 0.0, 1.0);
  o.uv = u;
  o.tint = tint;
  return o;
}

@fragment
fn fs_quad(i: Quad) -> @location(0) vec4f {
  let c = textureSampleLevel(pic, smooth_, i.uv, 0.0);
  return vec4f(c.rgb * i.tint.rgb, c.a) * i.tint.a;
}
