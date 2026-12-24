// Makes native/assets/figfonts.txt: the ASCII fonts of the words wallpaper,
// taken from figlet (a dev dependency), with only the letters it can use.
// Also native/src/scenes/words/figlet-samples.txt: a few lines as figlet itself
// writes them, which writing's tests hold ours to.
// Run after changing the list: bun scripts/words-fonts.js
import figlet from "figlet";
import { readFileSync, writeFileSync } from "node:fs";

const FONTS = { slant: "Slant", big: "Big", doom: "Doom", larry: "Larry 3D", colossal: "Colossal", alligator: "Alligator" };
const GERMAN = [196, 214, 220, 228, 246, 252, 223]; // after the ASCII letters, in this order
let out = "";
let samples = "";
for (const [id, name] of Object.entries(FONTS)) {
  const lines = readFileSync(`node_modules/figlet/fonts/${name}.flf`, "latin1").split(/\r?\n/);
  const head = lines[0].split(/\s+/);
  const blank = head[0].at(-1), height = Number(head[1]), rules = Number(head[4]) & 63, comments = Number(head[5]);
  const author = lines.slice(1, 1 + comments).find((l) => / by |jon@/i.test(l))?.trim() ?? "";
  out += `font ${id} ${height} ${rules} ${blank} ${author}\n`;
  let at = 1 + comments;
  const glyph = (code) => {
    const rows = lines.slice(at, at + height).map((l) => l.replace(/\s+$/, "")).map((l) => l.replace(new RegExp(`\\${l.at(-1)}+$`), ""));
    at += height;
    const inked = rows.some((r) => r.replaceAll(blank, " ").trim());
    // each row ends in a tick, so nothing trims its spaces
    if (code === 32 || inked) out += `char ${code}\n${rows.map((r) => r + "¶").join("\n")}\n`;
  };
  for (let c = 32; c <= 126; c++) glyph(c);
  for (const c of GERMAN) if (at + height <= lines.length) glyph(c);
  while (at + height < lines.length) {
    const tag = lines[at++].trim().split(/\s+/)[0];
    const code = /^0x/i.test(tag) ? parseInt(tag, 16) : /^0\d/.test(tag) ? parseInt(tag, 8) : Number(tag);
    if (!Number.isInteger(code)) break;
    if (code > 0xa0 && code <= 0x17f && !GERMAN.includes(code)) glyph(code);
    else at += height;
  }
  for (const text of ["the light", "stays", "Make it 100%!", "(x) = {y} & z?", "WAVY fjord"]) samples += `${id}\t${text}\n${figlet.textSync(text, { font: name }).split("\n").map((l) => l.trimEnd() + "¶").join("\n")}\n`;
}
writeFileSync("native/assets/figfonts.txt", out);
writeFileSync("native/src/scenes/words/figlet-samples.txt", samples);
console.log(`${(out.length / 1024).toFixed(0)} KB`);
