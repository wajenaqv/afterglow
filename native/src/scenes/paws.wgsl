// Paws (src/wallpapers/paws.js PAWS_GLSL): glowing paw prints. The prints that
// are glowing come as a small float texture (row 0: x, y, cos, sin of the
// heading; row 1: colour, glow). x[0]: how many, the print's size U; x[1]: the
// scene's own background light.
@group(0) @binding(3) var prints: texture_2d<f32>;

fn ellipseD(p: vec2f, c: vec2f, r: vec2f) -> f32 {
  return (length((p - c) / r) - 1.0) * min(r.x, r.y);
}
// one bean's light: translucent, a little brighter towards its edge, with a soft halo
fn bean(d: f32) -> f32 {
  if (d < 0.0) {
    return 0.62 + 0.38 * smoothstep(-0.09, 0.0, d);
  }
  return 0.32 * exp(-d / 0.07);
}
fn printLight(l: vec2f) -> f32 {
  var s = bean(ellipseD(l, vec2f(0.62, -0.27), vec2f(0.25, 0.15))); // tall middle toes
  s += bean(ellipseD(l, vec2f(0.62, 0.27), vec2f(0.25, 0.15)));
  s += bean(ellipseD(l, vec2f(0.3, -0.64), vec2f(0.17, 0.155))); // smaller outer toes, lower
  s += bean(ellipseD(l, vec2f(0.3, 0.64), vec2f(0.17, 0.155)));
  // the pad: a rounded triangle with a flat base
  s += bean(min(max(ellipseD(l, vec2f(-0.34, 0.0), vec2f(0.36, 0.52)), -(l.x + 0.62)), length(l - vec2f(-0.06, 0.0)) - 0.21));
  return s;
}
fn sampleCell(P: vec2f, c: vec2i) -> vec4f {
  var col = u.x[1].rgb;
  let U = u.x[0].y;
  let reach = U * 1.15;
  let n = i32(u.x[0].x);
  for (var i = 0; i < n; i++) {
    let a = textureLoad(prints, vec2i(i, 0), 0);
    let d = P - a.xy;
    if (dot(d, d) > reach * reach) {
      continue;
    }
    let l = printLight(vec2f(d.x * a.z + d.y * a.w, -d.x * a.w + d.y * a.z) / U);
    if (l > 0.01) {
      let b = textureLoad(prints, vec2i(i, 1), 0);
      col += b.rgb * (1.25 * l * b.a);
    }
  }
  return vec4f(col, 1.0);
}
