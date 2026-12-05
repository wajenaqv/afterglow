// WOFF 1 -> TTF (each table is zlib-compressed or stored). Dev tool for the spike's font.
const fs = require("fs"), zlib = require("zlib");
const [src, out] = process.argv.slice(2);
const b = fs.readFileSync(src);
if (b.toString("latin1", 0, 4) !== "wOFF") throw new Error("not WOFF 1");
const flavor = b.readUInt32BE(4), n = b.readUInt16BE(12);
const tables = [];
for (let i = 0; i < n; i++) {
  const o = 44 + i * 20;
  const t = { tag: b.subarray(o, o + 4), off: b.readUInt32BE(o + 4), comp: b.readUInt32BE(o + 8), len: b.readUInt32BE(o + 12), sum: b.readUInt32BE(o + 16) };
  const raw = b.subarray(t.off, t.off + t.comp);
  t.data = t.comp < t.len ? zlib.inflateSync(raw) : raw;
  tables.push(t);
}
const pow = 2 ** Math.floor(Math.log2(n));
const head = Buffer.alloc(12 + n * 16);
head.writeUInt32BE(flavor, 0);
head.writeUInt16BE(n, 4);
head.writeUInt16BE(pow * 16, 6);
head.writeUInt16BE(Math.log2(pow), 8);
head.writeUInt16BE(n * 16 - pow * 16, 10);
let off = head.length;
const parts = [head];
tables.forEach((t, i) => {
  const o = 12 + i * 16;
  t.tag.copy(head, o);
  head.writeUInt32BE(t.sum, o + 4);
  head.writeUInt32BE(off, o + 8);
  head.writeUInt32BE(t.len, o + 12);
  const pad = (4 - (t.len % 4)) % 4;
  parts.push(t.data, Buffer.alloc(pad));
  off += t.len + pad;
});
fs.writeFileSync(out, Buffer.concat(parts));
console.log(out, off, "bytes");
