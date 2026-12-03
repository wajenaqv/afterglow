// The attractor on the GPU, through points-gl.js: every vertex starts at its own
// fixed random spot and goes through the map some twenty times. The same maths
// as light() and sample() in attractor.js: keep them in step.

import { pointsGL } from "./points-gl.js";
import { INK } from "./points-cpu.js";

const POINTS = 900000;

const VS = `
uniform vec4 uMap;      // a b c d
uniform vec2 uRot;      // cos, sin
uniform vec4 uPlace;    // centre, scale (screen heights)
uniform vec3 uA, uB;    // the two hues
uniform float uT, uGain;
uniform vec4 uLine;     // a thread: start, direction
uniform vec4 uThread;   // colour, and points in it (0 = the veils)
uniform int uSteps;
vec2 map(vec2 p) {
  return vec2(sin(uMap.x * p.y) + uMap.z * cos(uMap.x * p.x), sin(uMap.y * p.x) + uMap.w * cos(uMap.y * p.y));
}
void main() {
  vec2 p;
  if (uThread.w > 0.5) {
    p = uLine.xy + uLine.zw * ((float(gl_VertexID) + 0.5) / uThread.w - 0.5);
    for (int k = 0; k < uSteps; k++) p = map(p);
    vCol = uThread.rgb * uGain;
  } else {
    p = vec2(rand(gl_VertexID, 1, 0), rand(gl_VertexID, 2, 0)) * 2.0 - 1.0;
    vec2 was = p;
    int n = 15 + gl_VertexID % 8;
    for (int k = 0; k < n; k++) { was = p; p = map(p); }
    float h = 0.5 + 0.5 * sin(1.1 * (p.x - was.x) + 0.7 * (p.y - was.y) + 0.03 * uT);
    vCol = mix(uA, uB, h) * uGain;
  }
  vec2 s = uPlace.xy + vec2(p.x * uRot.x - p.y * uRot.y, p.x * uRot.y + p.y * uRot.x) * uPlace.zw;
  gl_Position = cellPos(s);
  gl_PointSize = 1.0;
}`;
// Looks b and c of attractor.js ?light= (a keeps points-gl.js's own): the same
// maths as sharpen() and inkLook() there
const f = (v) => v.toFixed(4);
function lookGLSL({ w, k, E, G, speck }) {
  return `
uniform highp sampler2D uAcc;
const float INK[${INK.length}] = float[${INK.length}](${INK.map((v) => v.toFixed(3)).join(", ")});
const float K3[3] = float[3](${f(w)}, ${f(1 - 2 * w)}, ${f(w)});
const float K5[5] = float[5](0.0625, 0.25, 0.375, 0.25, 0.0625);
float hash3(int x, int y, int z) { // common.js hash()
  uint h = uint(x) * 374761393u + uint(y) * 668265263u + uint(z) * 2147483647u;
  h = (h ^ (h >> 13u)) * 1274126177u;
  return float(h ^ (h >> 16u)) / 4294967296.0;
}
vec4 sampleCell4(vec2 P) {
  ivec2 at = ivec2(floor(gl_FragCoord.xy)), size = textureSize(uAcc, 0);
  vec3 near = vec3(0.0), wide = vec3(0.0);
  for (int y = -2; y <= 2; y++)
    for (int x = -2; x <= 2; x++) {
      ivec2 j = at + ivec2(x, y);
      if (j.x < 0 || j.y < 0 || j.x >= size.x || j.y >= size.y) continue;
      vec3 v = texelFetch(uAcc, j, 0).rgb;
      wide += v * K5[x + 2] * K5[y + 2];
      if (abs(x) <= 1 && abs(y) <= 1) near += v * K3[x + 1] * K3[y + 1];
    }
  vec3 s = max(${f(1 + k)} * near - ${f(k)} * wide, 0.0);
  float top = max(s.r, max(s.g, s.b));
  if (top <= 0.0) return vec4(0.0);
  float full = 1.0 - exp(-top * ${f(E)}), tone = 0.44 * pow(full, ${f(G)});
  int n = 0;
  float lift = 0.8;
  if (tone < ${f(speck)}) {
    if (hash3(at.x, at.y, 5) >= pow(tone / ${f(speck)}, 1.5)) return vec4(0.0);
  } else {
    while (n < ${INK.length - 1} && INK[n] < tone * 1.2) n++;
    lift = min(1.0, tone / INK[n]);
  }
  vec3 c = s / top;
  c += (1.0 - c) * 0.3 * smoothstep(0.75, 1.0, full);
  c = clamp(c * lift + (hash3(at.x, at.y, 7) - 0.5) / 63.0, 0.0, 1.0);
  return vec4(floor(c * 63.0 + 0.5) * 4.0 / 255.0, float(n) + 1.0);
}`;
}

export function attractorGL(next, look) {
  const spec = pointsGL({
    vs: VS,
    draw(gl, u, { cols, rows }) {
      const { F, PAL, cw, ch, VEIL, THREAD } = next();
      gl.uniform2f(u.uCell, cw, ch);
      gl.uniform4f(u.uMap, F.a, F.b, F.c, F.d);
      gl.uniform2f(u.uRot, F.cs, F.sn);
      gl.uniform4f(u.uPlace, F.cx, F.cy, F.sx, F.sy);
      gl.uniform3f(u.uA, ...PAL.a);
      gl.uniform3f(u.uB, ...PAL.b);
      gl.uniform1f(u.uT, F.t);
      gl.uniform4f(u.uThread, 0, 0, 0, 0);
      gl.uniform1f(u.uGain, ((VEIL * (1 + 1.2 * F.flash) * cols * rows) / POINTS) * (0.06 / (F.sx * F.sy)) * 0.9);
      gl.drawArrays(gl.POINTS, 0, POINTS);
      for (const t of F.threads) {
        const N = t.bead ? 500 : 5000;
        gl.uniform4f(u.uLine, t.x, t.y, t.dx, t.dy);
        gl.uniform4f(u.uThread, ...t.colour, N);
        gl.uniform1i(u.uSteps, t.n);
        gl.uniform1f(u.uGain, ((THREAD * t.k * 5000) / N) * (t.bead ? 0.35 : 1) * (0.0076 / ch));
        gl.drawArrays(gl.POINTS, 0, N);
      }
    },
  });
  if (look) spec.glsl = lookGLSL(look);
  return spec;
}
