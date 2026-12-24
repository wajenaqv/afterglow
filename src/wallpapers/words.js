// The words wallpaper's text (native/src/scenes/words.rs): how what someone
// types is kept, and what each font can write, so Settings can say what is
// left out. native/src/scenes/words/writing.rs has tests that fail when the
// letters here and the ones it draws differ.

/** What is written when the box is empty (words.rs DEFAULT) */
export const DEFAULT = "the light\nthat\nstays";
/** How much can be typed */
export const MOST = 80;

// every letter and sign our own drawn hands have (blackletter, italic, brush, one line)
export const DRAWN = `!"#\$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_\`abcdefghijklmnopqrstuvwxyz{|}~ÀÁÂÃÄÅÇÈÉÊËÌÍÎÏÑÒÓÔÕÖÙÚÛÜÝàáâãäåçèéêëìíîïñòóôõöùúûüýÿĀāĂăĄąĆćĈĉĊċČčĎďĒēĔĕĖėĘęĚěĜĝĞğĠġĢģĤĥĨĩĪīĬĭĮįİĴĵĶķĹĺĻļĽľŃńŅņŇňŌōŎŏŔŕŖŗŘřŚśŜŝŞşŠšŢţŤťŨũŪūŬŭŮůŲųŴŵŶŷŸŹźŻżŽžḂḃḊḋḐḑḞḟḠḡḢḣḦḧḨḩḰḱḾḿṀṁṄṅṔṕṖṗṘṙṠṡṪṫṼṽẀẁẂẃẄẅẆẇẊẋẌẍẎẏẐẑẗẘẙẼẽỲỳỸỹ`;
// what JetBrains Mono has, as pairs: from, to, from, to ...
export const MONO = `!~¡¬®ıĴſƏƏƒƒƠơƯưǍǎǦǧǪǫǴǵǼǿȘțȲȳȷȷəəʹʺʼʼˆˇˉˉ˚˚˜˝˳˳˷˷ʹ͵;;΄ΊΌΌΎΡΣϏϗϗЁЌЎяёќўџҐґẀẅẞẞẠỹ₫€₮₮₽₽₿₿ℓℓ№№™™↑↑↓↓−−∕∕`;

// the ASCII fonts have every letter and sign on a keyboard, and beyond it:
export const EXTRA = {
  slant: "¡¢£¤¥¦§¨©ª«¬­®¯°±²³´µ¶·¸¹º»¼½¾¿ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÐÑÒÓÔÕÖ×ØÙÚÛÜÝÞßàáâãäåæçèéêëìíîïðñòóôõö÷øùúûüýþÿ",
  big: "¡¢£¤¥¦§¨©ª«¬­®¯°±²³´µ¶·¸¹º»¼½¾¿ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÐÑÒÓÔÕÖ×ØÙÚÛÜÝÞßàáâãäåæçèéêëìíîïðñòóôõö÷øùúûüýþÿ",
  doom: "ÄÖÜßäöü",
  larry: "ÄÖÜßäöü",
  colossal: "ÄÖÜßäöü",
  alligator: "",
  shadow: "",
};

/** What was typed as the settings keep it (writing.rs decode): letters and
 * digits as they are, anything else as its number in hexadecimal between
 * dashes ("the light" is "the-20-light"), so it is safe in a query */
export function encode(text) {
  const plain = text.normalize("NFC").replace(/\r\n?/g, "\n");
  return [...plain].map((c) => (/[a-zA-Z0-9]/.test(c) ? c : `-${c.codePointAt(0).toString(16)}-`)).join("");
}
export function decode(kept) {
  return String(kept)
    .split("-")
    .map((piece, k) => {
      if (k % 2 === 0) return piece;
      const n = parseInt(piece, 16);
      return n > 0 && n <= 0x10ffff ? String.fromCodePoint(n) : "";
    })
    .join("");
}

const pairs = [...MONO];
const inMono = (c) => {
  for (let i = 0; i < pairs.length; i += 2) if (c >= pairs[i] && c <= pairs[i + 1]) return true;
  return false;
};
const drawn = new Set(DRAWN);
/** Can a font (its key in the catalog; "" is Slant) write this character? */
export function writes(font, c) {
  if (font === "mono") return inMono(c);
  const more = EXTRA[font || "slant"];
  return more === undefined ? drawn.has(c) : (c >= "!" && c <= "~") || more.includes(c);
}
// signs people's keyboards make for them, written as the plain ones (writing.rs lines)
const PLAIN = { "‘": "'", "’": "'", "“": '"', "”": '"', "–": "-", "—": "-", "…": "..." };

/** What Settings says about a text in a font: letters left out, and lines cut short */
export function check(text, font, fontName) {
  const cant = new Set(), lines = [];
  const plain = text.normalize("NFC").replace(/[‘’“”–—…]/g, (c) => PLAIN[c]);
  for (const raw of (writes(font, "ß") ? plain : plain.replace(/ß/g, "ss")).split("\n")) {
    let line = 0;
    for (const word of raw.split(/\s+/)) {
      const n = [...word].filter((c) => writes(font, c) || (cant.add(c), false)).length;
      if (!n) continue;
      if (line && line + 1 + n > 18) lines.push(line), (line = n);
      else line += n + (line ? 1 : 0);
    }
    if (line) lines.push(line);
  }
  const say = [];
  const left = [...cant];
  if (left.length) say.push(`${fontName} can't write ${left.join(" ")} yet, so it's left out${font !== "mono" && left.every(inMono) ? "; JetBrains Mono can" : ""}`);
  if (lines.length > 3 || lines.some((n) => n > 18)) say.push("only three lines of 18 letters fit");
  if (text.trim() && !lines.length) say.push("nothing left to write, so it shows the usual words");
  return say.join(". ");
}
