// What the tools' pages are made of: rows of a label and a control, in the
// brand's own controls. Each returns HTML; toolspage.js hears the clicks:
//   data-set / data-v   a choice: that setting becomes this value
//   a checkbox's name   that setting on or off
//   data-do / data-value   something to do now (Rust's tool_do; value is JSON)
//   data-keys           a setting that is keys: click, then press them

export const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const json = (v) => esc(JSON.stringify(v));

/** On a Mac? The pages say what's true there: other names, and what it can't do */
export const MAC = /Mac/.test(navigator.userAgent);
export const SYSTEM = MAC ? "macOS" : "Windows";
export const PC = MAC ? "Mac" : "PC";

/** A row: { l: label, s: a line under it, c: its control, off: why not now or true, wide } */
export const row = ({ l = "", s = "", c = "", off = false, wide = false, sub = false }) =>
  `<div class="t-row${wide ? " wide" : ""}${off ? " t-off" : ""}${sub ? " t-sub" : ""}"><div class="t-l">${l}${s ? `<small>${s}</small>` : ""}</div><div class="t-c">${c}</div></div>`;

/** A group of rows under a small heading, `note` beside it */
export const group = (title, rows, note = "") => `<div class="t-group">${title ? `<h3 class="sub">${title}${note ? ` <small>${note}</small>` : ""}</h3>` : ""}${rows.filter(Boolean).map((r) => (typeof r === "string" ? r : row(r))).join("")}</div>`;

/** Pick one of a few: `choices` [value, words] */
export const seg = (key, now, choices, label = key) =>
  `<div class="seg" role="group" aria-label="${esc(label)}">${choices.map(([v, w]) => `<button type="button" data-set="${key}" data-v="${esc(v)}" aria-pressed="${String(v) === String(now)}">${esc(w)}</button>`).join("")}</div>`;

/** [x] on, [ ] off */
export const tick = (key, on, words = on ? "on" : "off", label = "") => `<label class="t-tick"><input type="checkbox" name="${key}"${on ? " checked" : ""}${label ? ` aria-label="${esc(label)}"` : ""} /> ${words}</label>`;

/** A button that does something now */
export const act = (words, what, value, { main = false, label = "", cls = "" } = {}) =>
  `<button type="button" class="${[main ? "use" : "", cls].filter(Boolean).join(" ")}" data-do="${esc(what)}" data-cmd="${esc(what)}"${value === undefined ? "" : ` data-value="${json(value)}"`}${label ? ` aria-label="${esc(label)}"` : ""}>${words}</button>`;

/** < value >: `data` goes on both arrows, with data-step -1 or 1 */
export const step = (words, data, label) =>
  `<span class="cyc"><button type="button" class="cyc-b" ${data} data-step="-1" data-cmd="${esc(label)}" aria-label="${esc(label)}: back">&lt;</button><span class="t-val">${words}</span><button type="button" class="cyc-b" ${data} data-step="1" data-cmd="${esc(label)}" aria-label="${esc(label)}: on">&gt;</button></span>`;

/** Ten characters, one for every tenth: click one, or the arrow keys */
export const bar = (level, data, label, off = false) => {
  const on = Math.round(Math.max(0, level ?? 0) / 10);
  return `<span class="bar10" role="slider" tabindex="${off ? -1 : 0}" aria-label="${esc(label)}" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${Math.max(0, level ?? 0)}" ${data}>${Array.from({ length: 10 }, (_, i) => `<i data-lv="${(i + 1) * 10}" class="${i < on ? "on" : ""}">${i < on ? "■" : "□"}</i>`).join("")}</span>`;
};
/** The level a click on a bar's character asks for: clicking the last lit one takes it off */
export const barLevel = (clicked, level) => (clicked === Math.round(Math.max(0, level) / 10) * 10 ? clicked - 10 : clicked);

/** The status line: state on | off | warn, buttons at its end */
export const status = (state, title, sub = "", buttons = "") =>
  `<div class="status-line" data-state="${state}"><span class="sl-dot"></span><div class="sl-what"><b>${title}</b><span>${sub}</span></div>${buttons ? `<span class="sl-act t-acts">${buttons}</span>` : ""}</div>`;

/** A line that asks before doing */
export const ask = (title, sub, buttons) => `<div class="status-line t-ask" data-state="warn"><span class="sl-dot"></span><div class="sl-what"><b>${title}</b><span>${sub}</span></div><span class="sl-act t-acts">${buttons}</span></div>`;

/** Numbers beside words: "1 dot", "3 dots" */
export const many = (n, word) => `${n} ${word}${n === 1 ? "" : "s"}`;
