// The focus companions, for the pictures on Settings → focus: decode, ember
// and sunset, each on a grid of characters. The desktop's are drawn natively
// (native/src/overlay/focus.rs), from the same maths: change both together.

/** id, what it does */
export const COMPANIONS = [["decode", "noise settles into a word"], ["ember", "cools as time passes"], ["sunset", "sinks, then its afterglow"]];

const CW = 8.4, CH = 15, W = 420, H = 300, COLS = Math.floor(W / CW), ROWS = Math.floor(H / CH);
const RAMP = " .:-=+*#%@";

// dark to white through AfterGlow green (brand.css, the same in every theme;
// the browser resolves it, so no colour is parsed here)
let palette = null;
function makePalette() {
  const c = new OffscreenCanvas(1, 1).getContext("2d", { willReadFrequently: true });
  c.fillStyle = getComputedStyle(document.documentElement).getPropertyValue("--logo-bottom").trim();
  c.fillRect(0, 0, 1, 1);
  const green = [...c.getImageData(0, 0, 1, 1).data].slice(0, 3);
  const to = (v, k) => green.map((g) => g + (v - g) * k);
  palette = [to(0, 0.8), to(0, 0.4), green, to(255, 0.7), [255, 255, 255]];
}

// ---------- helpers ----------
const hash = (a, b) => { const s = Math.sin(a * 127.1 + b * 311.7) * 43758.5453; return s - Math.floor(s); };
const clamp = (x, a = 0, b = 1) => Math.max(a, Math.min(b, x));
const smooth = (a, b, x) => { const t = clamp((x - a) / (b - a)); return t * t * (3 - 2 * t); };
function heat(h) {           // 0..1 along the palette's ramp
  const P = palette, x = clamp(h) * (P.length - 1), i = Math.min(P.length - 2, Math.floor(x)), f = x - i;
  return P[i].map((v, k) => Math.round(v + (P[i + 1][k] - v) * f));
}
function vnoise(x, y) {
  const xi = Math.floor(x), yi = Math.floor(y), xf = x - xi, yf = y - yi, u = xf * xf * (3 - 2 * xf), v = yf * yf * (3 - 2 * yf);
  const a = hash(xi, yi), b = hash(xi + 1, yi), c = hash(xi, yi + 1), d = hash(xi + 1, yi + 1);
  return a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v;
}

// one cell: brightness b (0..1+), colour from heat h, optional fixed glyph
function put(ctx, c, r, b, h, glyph, t) {
  if (b < 0.035) return;
  if (b < 0.13) { if (hash(c * 3.1 + Math.floor(t * 1.5), r * 1.7) > b * 6) return; b = 0.16; glyph = glyph || "."; }  // faint light breaks into specks
  const [R, G, B] = heat(h);
  const g = glyph || RAMP[Math.min(9, Math.max(1, Math.floor(Math.min(1, b) * 10)))];
  ctx.fillStyle = `rgba(${R},${G},${B},${Math.min(1, 0.22 + b * 0.85)})`;
  if (b > 0.65) { ctx.shadowColor = `rgba(${R},${G},${B},.9)`; ctx.shadowBlur = 7; } else ctx.shadowBlur = 0;
  ctx.fillText(g, c * CW, r * CH);
}

// ---------- 1. decode: noise settles into the word, then loosens on the break ----------
const FONT = {
  B: ["####.", "#...#", "####.", "#...#", "####."], R: ["####.", "#...#", "####.", "#..#.", "#...#"],
  E: ["#####", "#....", "####.", "#....", "#####"], A: [".###.", "#...#", "#####", "#...#", "#...#"], K: ["#...#", "#..#.", "###..", "#..#.", "#...#"],
};
const WORD = "BREAK", BW = WORD.length * 6 - 1 + 4, BH = 9;   // block: word plus a margin of 2
const B0c = Math.floor((COLS - BW) / 2), B0r = Math.floor((ROWS - BH) / 2);
const lit = (c, r) => { const wr = r - 2, wc = c - 2; if (wr < 0 || wr > 4 || wc < 0 || wc >= WORD.length * 6 - 1) return false; const L = Math.floor(wc / 6), k = wc % 6; return k < 5 && FONT[WORD[L]][wr][k] === "#"; };
const NOISE = "!#$%&*+=?<>/\\|~^0123456789abcdef";
function decode(ctx, t, ph, p) {
  ctx.textBaseline = "top";
  for (let r = 0; r < BH; r++) for (let c = 0; c < BW; c++) {
    const gc = B0c + c, gr = B0r + r, L = lit(c, r);
    if (ph === "focus") {
      const front = p * (BW + 3) - 1.5, settled = c + hash(c, r) * 1.2 < front;   // a soft front moving left to right
      const fadeIn = smooth(0, 0.02, p);
      if (settled) { if (L) put(ctx, gc, gr, 0.95, 0.72, "#", t); else if (hash(c * 7, r * 3) > 0.9) put(ctx, gc, gr, 0.1, 0.4, ".", t); continue; }
      const tick = Math.floor(t * 11 + hash(c, r) * 9);
      const ch = NOISE[Math.floor(hash(c + tick * 0.37, r + tick * 0.11) * NOISE.length)];
      const b = (0.28 + 0.3 * hash(c * 5 + tick, r)) * fadeIn * (1 - 0.35 * smooth(front - 4, front, c));
      put(ctx, gc, gr, b, 0.45, ch, t);
    } else if (L) {
      // the word loosens: each lit cell drifts off as a speck and fades
      const q = p, s = hash(c * 13, r * 7), drift = smooth(s * 0.35, s * 0.35 + 0.5, q);
      const dx = (hash(c, r * 9) - 0.5) * 3 * drift, dy = -(1 + 4 * hash(c * 3, r)) * drift;
      const b = 0.95 * (1 - smooth(0.15 + s * 0.4, 0.75 + s * 0.25, q));
      if (b < 0.04) continue;
      const g = drift < 0.15 ? "#" : drift < 0.5 ? "*" : drift < 0.8 ? "+" : ".";
      const [R, G, B] = heat(0.72 - 0.25 * drift);
      ctx.fillStyle = `rgba(${R},${G},${B},${b})`; ctx.shadowColor = `rgba(${R},${G},${B},.8)`; ctx.shadowBlur = b > 0.5 ? 7 : 0;
      ctx.fillText(g, (gc + dx) * CW, (gr + dy) * CH);
    }
  }
  ctx.shadowBlur = 0;
}

// ---------- 2. sunset: the sun sinks; the afterglow is the break ----------
function sunset(ctx, t, ph, p) {
  ctx.textBaseline = "top";
  const hz = ROWS - 6, sx = COLS / 2, R = 3.1;
  const sy = ph === "focus" ? 2.5 + (hz + R * 0.95 - 2.5) * Math.pow(p, 1.15) : 99;   // centre row; set by the end of the round
  const rise = ph === "focus" ? smooth(0, 0.025, p) : 0;
  const glowAmt = ph === "focus" ? smooth(0.6, 1, p) : 1 - smooth(0, 1, p) * 0.85;    // horizon glow grows near the end, lingers on the break
  for (let r = 0; r < ROWS; r++) for (let c = 0; c < COLS; c++) {
    const dx = (c - sx) * CW / CH, dy = r - sy, d = Math.hypot(dx, dy);
    let b = 0, h = 0.6, g = null;
    if (r < hz) {
      const disc = smooth(R + 0.6, R - 0.4, d), halo = 0.5 * Math.exp(-(d - R) / 1.6) * (d > R ? 1 : 0);
      b += (disc * 1.05 + halo) * rise;
      h = 0.55 + 0.4 * (1 - p) * (ph === "focus" ? 1 : 0) + disc * 0.2;      // white-hot high up, warmer as it sinks
      // the afterglow: a band along the horizon, widest under where the sun went
      const across = Math.exp(-Math.pow((c - sx) / (COLS * 0.42), 2)), up = hz - r;
      const ag = glowAmt * across * Math.exp(-up / (ph === "focus" ? 1.8 : 3.2 - 1.6 * p)) * 1.05;
      if (ag > b) { b = ag; h = 0.35 + 0.35 * across; }
      // stars on the break
      if (ph === "break" && up > 3 && hash(c * 17, r * 31) > 0.975) { const tw = 0.5 + 0.5 * Math.sin(t * 1.3 + c * r); const sb = smooth(0.1 + hash(c, r) * 0.5, 0.6 + hash(c, r) * 0.4, p) * (0.35 + 0.35 * tw); if (sb > b) { b = sb; h = 0.85; g = sb > 0.5 ? "*" : "+"; } }
    } else if (r === hz) {
      b = 0.18 + 0.6 * glowAmt * Math.exp(-Math.pow((c - sx) / (COLS * 0.3), 2)); h = 0.6; g = "_";
    } else {
      // water: a broken reflection of the sun and the glow
      const wv = vnoise(c * 0.5 + t * 0.4, r * 1.3), str = Math.exp(-Math.pow((c - sx) / (2.2 + (r - hz) * 0.6), 2));
      const src = ph === "focus" ? rise * (0.35 + 0.5 * smooth(0.5, 1, p)) : 0.6 * glowAmt;
      b = src * str * (wv > 0.55 ? 0.9 : 0) * Math.exp(-(r - hz) / 4); h = 0.5; g = "~";
    }
    put(ctx, c, r, b, h, g, t);
  }
  ctx.shadowBlur = 0;
}

// ---------- 3. ember: cools through the round, ash on the break ----------
let sparks = [];
function ember(ctx, t, ph, p, dt) {
  ctx.textBaseline = "top";
  const cx = COLS / 2, cy = ROWS * 0.58, R = 4.2;
  const hot = ph === "focus" ? (1 - 0.82 * p) * smooth(0, 0.02, p) : 0.18 * (1 - smooth(0, 0.3, p));
  for (let r = 0; r < ROWS; r++) for (let c = 0; c < COLS; c++) {
    const dx = (c - cx) * CW / CH, dy = (r - cy) * 1.25, d = Math.hypot(dx, dy);
    const shape = smooth(R + 0.8, R - 1.2, d + (vnoise(c * 0.6, r * 0.6) - 0.5) * 2.2);
    if (shape <= 0.01) { const halo = 0.22 * hot * Math.exp(-(d - R) / 2.2); put(ctx, c, r, halo, 0.35 + 0.3 * hot, null, t); continue; }
    const flick = vnoise(c * 0.45 + t * 0.7, r * 0.45 - t * 0.5);
    const core = smooth(R, 0, d);
    let b = shape * (0.25 + hot * (0.55 + 0.6 * core) * (0.7 + 0.5 * flick));
    let h = clamp(0.25 + hot * (0.35 + 0.5 * core) + 0.1 * flick);
    let g = null;
    if (ph === "break") {          // ash: grey dust with a last glint here and there
      b = shape * (0.16 + 0.08 * hash(c, r)); h = 0.08; g = ".:"[Math.floor(hash(c * 3, r) * 2)];
      const glint = hash(c * 7, r * 5) > 0.93 ? (1 - smooth(0, 0.7, p)) * (0.5 + 0.5 * Math.sin(t * 2 + c)) : 0;
      if (glint > 0.1) { b = 0.3 + 0.5 * glint; h = 0.55; g = "*"; }
    }
    put(ctx, c, r, b, h, g, t);
  }
  // sparks rise now and then, more when it's hot
  if (ph === "focus" && Math.random() < hot * dt * 3) sparks.push({ x: cx + (Math.random() - 0.5) * 4, y: cy - 2, t0: t, v: 2 + Math.random() * 2, w: Math.random() * 6 });
  sparks = sparks.filter(s => t - s.t0 < 2.2);
  for (const s of sparks) {
    const a = t - s.t0, b = 0.9 * (1 - a / 2.2);
    const [R0, G0, B0] = heat(0.75);
    ctx.fillStyle = `rgba(${R0},${G0},${B0},${b})`; ctx.shadowColor = `rgba(${R0},${G0},${B0},.9)`; ctx.shadowBlur = 6;
    ctx.fillText(a < 0.6 ? "*" : "'", (s.x + Math.sin(a * 3 + s.w) * 0.8) * CW, (s.y - a * s.v) * CH);
  }
  ctx.shadowBlur = 0;
}

/** One moment of a companion: `phase` focus or break, `p` how far through it (0 to 1),
    `t` and `dt` seconds */
export function drawCompanion(canvas, id, t, phase, p, dt) {
  if (!palette) makePalette();
  const g = canvas.getContext("2d");
  g.shadowBlur = 0;
  g.fillStyle = "black";
  g.fillRect(0, 0, W, H);
  g.font = `${CH * 0.86}px "JetBrains Mono", Consolas, monospace`;
  ({ decode, ember, sunset })[id](g, t, phase, p, dt);
}
