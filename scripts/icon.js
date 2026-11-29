// Generates the AfterGlow logo: "AG" in figlet's Slant font (the README
// banner's style), drawn as vector strokes so it's crisp at every size and
// needs no font. Each character of the figlet art becomes a stroke inside
// its cell:  _ bottom edge   / and \ corner to corner   | down the middle.
// Neighbouring strokes meet exactly, as the characters do in a monospace font.
//
//   assets/icon/app.svg        the app icon: black rounded square, the AG
//                              fading white to brand green, with a soft glow
//   assets/icon/tray.svg       Windows tray: bold green AG, transparent, no glow
//   assets/icon/tray-mac.svg   macOS menu bar: bold black AG (a template image
//                              that macOS tints for light and dark menu bars)
//
// Run: bun scripts/icon.js && bun run tauri icon assets/icon/app.svg && bun scripts/icon-ico.js
// (src-tauri/icons/ then holds every size; tray PNGs: see docs/architecture.md)

import { mkdirSync, writeFileSync } from "node:fs";

// Brand colours (src/brand.css)
const FG = "#33ff99";
const TOP = "#ffffff";
const BG = "#000000";

// figlet -f slant AG
const ART = [
  "    ___   ______",
  "   /   | / ____/",
  "  / /| |/ / __  ",
  " / ___ / /_/ /  ",
  "/_/  |_\\____/   ",
];
const COLS = Math.max(...ART.map((l) => l.length));
const ROWS = ART.length;

// Stroke segments in cell units (x across, y down; a cell is 1 x 2, like a
// monospace character)
function segments() {
  const out = [];
  ART.forEach((line, r) => {
    [...line].forEach((ch, c) => {
      const x = c, y = r * 2;
      if (ch === "_") out.push([x, y + 2, x + 1, y + 2]);
      else if (ch === "/") out.push([x, y + 2, x + 1, y]);
      else if (ch === "\\") out.push([x, y, x + 1, y + 2]);
      else if (ch === "|") out.push([x + 0.5, y, x + 0.5, y + 2]);
    });
  });
  return out;
}

// Where the strokes actually are, in cell units. Layouts centre THIS, not the
// character grid: the art's top row only draws underscores at the bottom of
// its cells, so centring the grid left the AG visibly low.
const BOX = (() => {
  const xs = segments().flatMap(([x1, , x2]) => [x1, x2]);
  const ys = segments().flatMap(([, y1, , y2]) => [y1, y2]);
  return { x0: Math.min(...xs), y0: Math.min(...ys), w: Math.max(...xs) - Math.min(...xs), h: Math.max(...ys) - Math.min(...ys) };
})();
// Optical nudge to the right, as a share of the tile: the letters lean right,
// and the A's foot reaching out bottom-left makes the eye read the whole AG
// as sitting left of centre. The macOS menu
// bar icon has no tile and is cropped to the letters, so it isn't nudged.
const NUDGE = 0.015;
// The (ox, oy) for path() that puts the strokes' centre at (cx, cy)
const centred = (unit, cx, cy) => [cx - (BOX.x0 + BOX.w / 2) * unit, cy - (BOX.y0 + BOX.h / 2) * unit];

// The strokes as one path, scaled by `unit` px per cell width, at (ox, oy)
function path(unit, ox, oy) {
  return segments()
    .map(([x1, y1, x2, y2]) => `M${(ox + x1 * unit).toFixed(2)} ${(oy + y1 * unit).toFixed(2)}L${(ox + x2 * unit).toFixed(2)} ${(oy + y2 * unit).toFixed(2)}`)
    .join("");
}

function appIcon() {
  const S = 1024;
  // macOS-style icon: a rounded square inset in the canvas
  const inset = 100, side = S - inset * 2, radius = 185;
  const unit = (side * 0.74) / COLS; // the art fills ~74% of the square's width
  const [ox, oy] = centred(unit, S / 2 + side * NUDGE, S / 2);
  const d = path(unit, ox, oy);
  // the fade runs over the letters themselves, top to bottom
  const top = oy + BOX.y0 * unit, bottom = top + BOX.h * unit;
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${S} ${S}" width="${S}" height="${S}">
  <defs>
    <linearGradient id="fade" gradientUnits="userSpaceOnUse" x1="0" y1="${top.toFixed(1)}" x2="0" y2="${bottom.toFixed(1)}">
      <stop offset="0" stop-color="${TOP}"/>
      <stop offset="1" stop-color="${FG}"/>
    </linearGradient>
    <filter id="glow" x="-20%" y="-20%" width="140%" height="140%">
      <feGaussianBlur stdDeviation="${(unit * 0.32).toFixed(1)}"/>
    </filter>
  </defs>
  <rect x="${inset}" y="${inset}" width="${side}" height="${side}" rx="${radius}" fill="${BG}"/>
  <rect x="${inset + 3}" y="${inset + 3}" width="${side - 6}" height="${side - 6}" rx="${radius - 3}" fill="none" stroke="${FG}" stroke-opacity="0.18" stroke-width="6"/>
  <path d="${d}" fill="none" stroke="${FG}" stroke-opacity="0.75" stroke-width="${(unit * 0.3).toFixed(1)}" stroke-linecap="round" filter="url(#glow)"/>
  <path d="${d}" fill="none" stroke="url(#fade)" stroke-width="${(unit * 0.15).toFixed(1)}" stroke-linecap="round" stroke-linejoin="round"/>
</svg>
`;
}

// Tray icons: the same AG with thick strokes so it still reads at 16-32 px.
// Windows: on a black rounded square like the app icon, so it stands out on
// light and dark taskbars alike. macOS: the AG alone in black, filling the
// square, as a template image (macOS recolours it for the menu bar).
function trayIcon({ colour, plate }) {
  const S = 256;
  const unit = (S * (plate ? 0.84 : 0.96)) / COLS;
  const [ox, oy] = centred(unit, S / 2 + S * NUDGE, S / 2);
  const back = plate ? `<rect width="${S}" height="${S}" rx="${S * 0.22}" fill="${BG}"/>\n  ` : "";
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${S} ${S}" width="${S}" height="${S}">
  ${back}<path d="${path(unit, ox, oy)}" fill="none" stroke="${colour}" stroke-width="${(unit * (plate ? 0.5 : 0.42)).toFixed(1)}" stroke-linecap="round" stroke-linejoin="round"/>
</svg>
`;
}

// macOS menu bar: the menu bar draws status icons 18 pt tall and keeps the
// aspect ratio (tray-icon crate), so the AG is cropped to its own bounds (a
// wide icon, no square padding) and drawn for exactly 36 px = 18 pt at 2x.
// A square icon left the AG at half height with 1 px strokes: thin, blurry;
// filling all 36 px looked too big next to the system icons, so the AG is
// ART px tall (~13 pt, like Wi-Fi / battery) centred in the 36 px canvas.
function trayIconMac() {
  const H = 36, ART = 26;
  const sw = 0.55; // stroke width in cells
  const unit = ART / (ROWS * 2 + sw);
  const W = Math.ceil((COLS + sw) * unit) + 2;
  const [ox, oy] = centred(unit, W / 2, H / 2);
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${W} ${H}" width="${W}" height="${H}">
  <path d="${path(unit, ox, oy)}" fill="none" stroke="#000000" stroke-width="${(unit * sw).toFixed(2)}" stroke-linecap="round" stroke-linejoin="round"/>
</svg>
`;
}

// The Settings sidebar's mark: the app icon's AG without its tile, cropped to
// the letters (with room for the glow). Put inline in the page (main.js), so
// its colours are the theme's: the fade from --mark-top to --mark-bottom and
// the glow in --mark-bottom, like the icon's white to brand green on black.
function sidebarMark() {
  const unit = 10; // px per cell width; the page sizes it with CSS
  const pad = unit * 0.6; // the glow's room around the strokes
  const W = BOX.w * unit + pad * 2, H = BOX.h * unit + pad * 2;
  const [ox, oy] = [pad - BOX.x0 * unit, pad - BOX.y0 * unit];
  const d = path(unit, ox, oy);
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${W.toFixed(1)} ${H.toFixed(1)}" role="img" aria-label="AfterGlow">
  <defs>
    <linearGradient id="ag-fade" gradientUnits="userSpaceOnUse" x1="0" y1="${pad.toFixed(1)}" x2="0" y2="${(H - pad).toFixed(1)}">
      <stop offset="0" style="stop-color: var(--mark-top, ${TOP})"/>
      <stop offset="1" style="stop-color: var(--mark-bottom, ${FG})"/>
    </linearGradient>
    <filter id="ag-glow" x="-20%" y="-20%" width="140%" height="140%">
      <feGaussianBlur stdDeviation="${(unit * 0.32).toFixed(1)}"/>
    </filter>
  </defs>
  <path d="${d}" fill="none" style="stroke: var(--mark-bottom, ${FG})" stroke-opacity="0.6" stroke-width="${(unit * 0.3).toFixed(1)}" stroke-linecap="round" filter="url(#ag-glow)"/>
  <path d="${d}" fill="none" stroke="url(#ag-fade)" stroke-width="${(unit * 0.17).toFixed(1)}" stroke-linecap="round" stroke-linejoin="round"/>
</svg>
`;
}

mkdirSync("assets/icon", { recursive: true });
writeFileSync("assets/icon/app.svg", appIcon());
writeFileSync("assets/icon/tray.svg", trayIcon({ colour: FG, plate: true }));
writeFileSync("assets/icon/tray-mac.svg", trayIconMac());
writeFileSync("assets/icon/mark.svg", sidebarMark());
console.log("wrote assets/icon/app.svg, tray.svg, tray-mac.svg, mark.svg");
