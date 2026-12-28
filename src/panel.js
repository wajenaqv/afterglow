// The tools' panel by the tray icon (tools/panel.rs): a row for each tool
// that's switched on, one click each, and a line to type the same things in
// ("focus 25", "timer 4 tea", "sound desk"; tools/line.rs reads it). It opens
// with the line focused, tells Rust how tall it is, and closes on Esc or a
// click elsewhere.

import "@fontsource/jetbrains-mono/400.css";
import { paint } from "./morph.js";
import { bar, barLevel, esc } from "./tools/parts.js";

const IN_APP = "__TAURI_INTERNALS__" in window;
const $ = (sel) => document.querySelector(sel);
const field = $("#cmd");
const rows = $("#rows");
const note = $("#note");

async function invoke(cmd, args = {}) {
  if (IN_APP) return (await import("@tauri-apps/api/core")).invoke(cmd, args);
  const { toolsStandIn } = await import("./tools/standin.js");
  const s = JSON.parse(localStorage.getItem("afterglow:settings")) ?? {};
  return toolsStandIn(cmd, args, s, () => localStorage.setItem("afterglow:settings", JSON.stringify(s)));
}

let state = null; // panel_state
let hints = []; // panel_suggest, while something is typed
let at = 0; // which of them Enter runs
let reply = ""; // what the last line did
const FOR_TOOL = { "find cursor": "find", "screen tests": "tests" }; // the names line.rs uses

// ---- drawing ----
const run = (words, line, pressed) => `<button type="button" data-run="${esc(line)}"${pressed === undefined ? "" : ` aria-pressed="${!!pressed}"`}>${words}</button>`;
const line = (name, what, cls = "") => `<div class="row"><span>${name}</span><div class="do ${cls}">${what}</div></div>`;
const link = (words, page) => `<button type="button" class="link" data-page="${page}">${words}</button>`;

function tools() {
  const s = state;
  const on = (id) => s.on.includes(id);
  const out = [];
  if (on("focus")) {
    const r = s.focus.round;
    const lengths = [...new Set([s.minutes, 25, 45, 60])].sort((a, b) => a - b).slice(0, 4);
    out.push(line("focus", r ? `<span class="${r.running ? "live" : ""}">${r.running ? r.phase : "paused"} ${r.left}</span>${run("stop", "focus stop")}` : lengths.map((n) => run(`${n} min`, `focus ${n}`)).join("")));
  }
  const t = s.focus.timer;
  out.push(line("timer", t ? `<span class="live">${esc(t.name || "timer")} ${t.left}</span>${run("stop", "timer stop")}` : [3, 5, 10, 30].map((n) => run(`${n} min`, `timer ${n}`)).join("")));
  if (s.monitors) {
    const first = s.monitors.monitors[0];
    out.push(line("monitors", first ? bar(first.level, "data-dim", "brightness of every monitor") + s.monitors.modes.slice(0, 6).map((m) => run(esc(m), m)).join("") : "<small>no monitor found yet</small>"));
  }
  if (s.sound) {
    const name = (id) => s.sound.names.find((n) => n[0] === id)?.[1] ?? "?";
    out.push(line("sound", s.sound.outs.map((id) => run(`${s.sound.main === id ? "●" : "○"} ${esc(name(id))}`, `sound ${name(id)}`, s.sound.main === id)).join("") || "<small>nothing plugged in</small>", "outs"));
    const moved = s.sound.rules.filter((r) => r.running && r.plugged && r.out !== s.sound.main);
    if (moved.length) out.push(line("", moved.slice(0, 3).map((r) => `<small>${esc(r.name)} → ${esc(name(r.out))}</small>`).join("")));
  }
  if (s.awake) out.push(line("awake", [["off", "awake off", "off"], ["1 hour", "awake 1 hour", "60"], ["until off", "awake", "on"]].map(([w, l, v]) => run(w, l, s.awake.choice === v)).join("") + (s.awake.word ? `<small>${s.awake.word === "on" ? "on now" : `${esc(s.awake.word)} so far`}</small>` : "")));
  if (s.batteries) out.push(line("batteries", s.batteries.slice(0, 4).map((d) => `<small${d.low ? ' class="low"' : ""}>${esc(d.name)} ${d.rough ? "~" : ""}${d.level}%${d.charging ? " +" : ""}</small>`).join("") || "<small>no wireless devices found</small>"));
  if (s.icons !== null) out.push(line("icons", run(`[${s.icons ? "x" : " "}] showing`, "icons", s.icons)));
  if (s.colours) {
    out.push(line("colour", run("pick from screen", "pick") + s.colours.map((c) => `<button type="button" class="dot" data-take="${esc(c)}" style="background:${esc(c)}" aria-label="copy ${esc(c)}" title="${esc(c)}"></button>`).join("")));
    if (s.picked) out.push(line("", `<span style="color:${esc(s.picked)}">${esc(s.picked)}</span><small>copied · use for:</small>${run("clock", "use clock")}${run("corners", "use corners")}${run("an app", "use an app")}`));
  }
  return out.join("");
}

function typed() {
  if (!hints.length) return `<div class="none">nothing by that name</div>`;
  return hints
    .map(([l, says], i) => {
      const off = says.endsWith("that tool is off") ? says.split(":")[0] : "";
      const page = off && (FOR_TOOL[off] ?? off);
      return `<button type="button" class="hint${i === at ? " at" : ""}" ${off ? `data-page="${esc(page)}"` : `data-run="${esc(l)}"`}>${esc(l)}<small>${esc(says)}${off ? " · turn it on" : ""}</small></button>`;
    })
    .join("");
}

function draw() {
  if (!state) return;
  paint(rows, field.value.trim() ? typed() : tools());
  const n = state.more;
  paint(note, reply ? esc(reply) : n ? `${n} more tool${n > 1 ? "s" : ""} · ${link("see them", "tools")}` : "type a tool, or click");
  fit();
}

// its own height, told to Rust when it changes (the first time shows the window)
let told = 0;
function fit() {
  const h = Math.ceil($("#panel").getBoundingClientRect().height);
  if (h === told) return;
  told = h;
  invoke("panel_fit", { height: h }).catch(() => {});
}

// ---- reading and doing ----
async function read() {
  try {
    state = await invoke("panel_state");
    draw();
  } catch (e) {
    reply = String(e);
  }
}
let asked = 0;
async function suggest() {
  const mine = ++asked;
  const list = field.value.trim() ? await invoke("panel_suggest", { typed: field.value }).catch(() => []) : [];
  if (mine !== asked) return; // typed on since
  hints = list;
  at = 0;
  draw();
}
async function go(what) {
  try {
    reply = (await invoke("panel_run", { line: what })) ?? "";
    field.value = "";
    hints = [];
  } catch (e) {
    reply = String(e?.message ?? e);
  }
  await read();
}
const page = (id) => invoke("panel_page", { page: id }).catch((e) => ((reply = String(e)), draw()));

document.addEventListener("click", (e) => {
  const lit = e.target.closest("[data-lv]");
  if (lit) return void go(`dim ${Math.max(0, barLevel(Number(lit.dataset.lv), state.monitors.monitors[0].level))}`);
  const b = e.target.closest("button");
  if (!b) return;
  if (b.dataset.run) go(b.dataset.run);
  else if (b.dataset.take) invoke("panel_take", { colour: b.dataset.take }).then(() => ((reply = ""), read()));
  else if ("page" in b.dataset) page(b.dataset.page);
});
field.addEventListener("input", () => {
  reply = "";
  suggest();
});
addEventListener("keydown", (e) => {
  if (e.key === "Escape") {
    // the line first, then the panel
    if (!field.value) return void invoke("panel_close").catch(() => {});
    field.value = "";
    return void suggest();
  }
  const slide = e.target.closest?.("[data-dim]");
  const by = { ArrowRight: 10, ArrowLeft: -10, ArrowUp: 10, ArrowDown: -10 }[e.key];
  if (slide && by) {
    e.preventDefault();
    return void go(`dim ${Math.max(0, Math.min(100, state.monitors.monitors[0].level + by))}`);
  }
  if (e.target !== field) return;
  if ((e.key === "ArrowDown" || e.key === "ArrowUp") && hints.length) {
    e.preventDefault();
    at = (at + (e.key === "ArrowDown" ? 1 : hints.length - 1)) % hints.length;
    draw();
  } else if (e.key === "Enter" && field.value.trim()) {
    // (what's typed goes even when its hints haven't come back yet)
    const first = rows.querySelector(".hint.at");
    if (first) first.click();
    else go(field.value);
  }
});

await document.fonts?.load('12.5px "JetBrains Mono"').catch(() => {});
await read();
field.focus();
setInterval(() => document.hidden || read(), 1000);
if (IN_APP) import("@tauri-apps/api/event").then(({ listen }) => listen("tools", read));
