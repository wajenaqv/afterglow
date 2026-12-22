// Settings → tools: the list of them all, and each tool's own page. One file a
// tool in src/tools/ says what its page shows; this one draws it, reads the
// tool's state from Rust while the page is open, and saves what's changed
// (tools/mod.rs: tools_state, tool_state, set_tool, set_tool_prefs, tool_do).
//
// Every tool has its switch at the top of its page. A tool that changes
// something on the computer itself says so there, and starts off.
//
// Also here: `tools-state`, an event on the document with every tool's word
// and the status bar's times, for the sidebar and the status bar.

import { paint } from "./morph.js";
import { drawCompanion } from "./companions.js";
import { esc, status } from "./tools/parts.js";
import { keyField, recorder } from "./tools/keys.js";
import align from "./tools/align.js";
import find from "./tools/find.js";
import focus from "./tools/focus.js";
import icons from "./tools/icons.js";
import monitors from "./tools/monitors.js";
import sound from "./tools/sound.js";
import tests from "./tools/tests.js";

const $ = (sel, root = document) => root.querySelector(sel);
const awake = { title: "keep awake", changes: ["whether the computer may sleep", "Off lets it sleep as usual"] };
const VIEWS = { align, awake, find, focus, icons, monitors, tests, sound };

/** id, name, what it does: A to Z by name */
export const TOOLS = [
  ["align", "align", "line up monitors of different sizes"],
  ["awake", "awake", "keep the computer from sleeping"],
  ["find", "find cursor", "shake the mouse or press Ctrl twice"],
  ["focus", "focus", "rounds and breaks; messages wait"],
  ["icons", "icons", "hide desktop icons until you need them"],
  ["monitors", "monitors", "brightness, input, dimming at night"],
  ["tests", "screen tests", "dead pixels, bleed, burn-in"],
  ["sound", "sound", "choose where it plays, app by app"],
];

export function startTools({ invoke, inApp }) {
  const states = {}; // id -> tool_state's last answer
  let list = null; // tools_state's last answer
  let changedAt = 0;
  let note = "";
  const page = () => location.hash.slice(1).split("/")[0];
  const shown = () => (VIEWS[page()] ? page() : "");

  const keys = recorder({
    invoke,
    redraw: () => draw(),
    say: (text) => tell(text),
    done: (key, value) => (key === "panel" ? savePanelKey(value) : save({ [key]: value })),
  });

  function tell(text) {
    note = text;
    draw();
  }

  // ---- drawing ----
  function head(id, state) {
    const v = VIEWS[id];
    const on = state.on;
    const says = state.cannot ? `This tool is ${state.cannot}.` : v.changes ? `<b>Changes your PC:</b> ${v.changes[0]}. ${v.changes[1]}. It starts off.` : `Changes nothing on your PC. Off takes away ${v.key ? "its key, " : ""}its line on the left and its place in the panel.`;
    return `<a class="t-back" href="#tools">‹ all tools</a><h2>${v.title}<button type="button" class="t-switch" data-switch-tool="${id}" data-cmd="${on ? "off" : "on"}" role="switch" aria-checked="${on}" aria-label="${v.title}"${state.cannot ? " disabled" : ""}>${on ? "on" : "off"}</button></h2><p class="dim t-touches">${says}</p>`;
  }
  const offLine = (id) => status("off", "off", VIEWS[id].changes ? "nothing on your PC is changed" : "its place in the panel is gone too");

  function drawTool(id) {
    const state = states[id];
    if (!state) return;
    const root = $(`#page-${id}`);
    paint($(".t-head", root), head(id, state) + (state.on ? "" : offLine(id)));
    const body = $(".t-body", root);
    body.classList.toggle("off", !state.on);
    body.inert = !state.on;
    // (awake's own page fills its body itself: awakepage.js)
    if (id === "awake") return;
    const v = VIEWS[id];
    const inner = v.view({ ...state, recording: keys.now });
    // off: its choices stay in view, greyed, without the line about now
    paint(body, `<p class="dim hint">${v.intro}</p>${inner}<p class="hint t-note" role="status">${esc(note)}</p>`);
  }

  function drawList() {
    if (!list) return;
    const rows = TOOLS.map(([id, name, says]) => {
      const t = list.list.find((x) => x.id === id);
      return `<li class="t-tool${t.on ? "" : " t-isoff"}"><label class="t-tick"><input type="checkbox" data-tool="${id}" aria-label="${name}"${t.on ? " checked" : ""}${t.cannot ? " disabled" : ""} /></label><a href="#${id}"><span>${name}<small>${says}</small></span><i class="${t.live ? "on" : ""}">${esc(t.cannot ?? t.text)}</i><span aria-hidden="true">›</span></a></li>`;
    });
    paint(
      $("#tools-list"),
      `<ul class="t-tools">${rows.join("")}</ul><div class="t-group"><h3 class="sub">the tools panel</h3><div class="t-row"><div class="t-l">open it anywhere<small>or click AfterGlow's icon ${list.mac ? "in the menu bar and choose Tools" : "by the clock"}. Only the tools that are on are in it, with a timer${list.mac ? "" : " and a colour picker"}</small></div><div class="t-c">${keyField("panel", list.panel_key, keys.now, list.panel_taken)}</div></div></div><p class="hint t-note" role="status">${esc(note)}</p>`,
    );
  }

  function draw() {
    if (shown()) drawTool(shown());
    else if (page() === "tools") drawList();
  }

  // ---- reading ----
  // one at a time, in order: a change's own read waits for the one under way
  let queue = Promise.resolve();
  let waiting = 0;
  function read() {
    waiting++;
    return (queue = queue.then(readOne).finally(() => waiting--));
  }
  async function readOne() {
    const id = shown();
    if (!id || document.hidden) return;
    const began = performance.now();
    try {
      const state = await invoke("tool_state", { id });
      // (an answer from before the last change would undo it on the page)
      if (began >= changedAt) {
        states[id] = state;
        if (id === shown()) drawTool(id);
      }
    } catch (e) {
      if (inApp) console.warn(`afterglow: ${e}`);
    }
  }
  async function readList() {
    if (document.hidden) return;
    const began = performance.now();
    const now = await invoke("tools_state").catch(() => null);
    if (!now || began < changedAt) return;
    list = now;
    if (page() === "tools") drawList();
    document.dispatchEvent(new CustomEvent("tools-state", { detail: list }));
  }
  const readAll = () => Promise.all([read(), readList()]);

  // ---- changing ----
  async function doing(promise) {
    changedAt = performance.now();
    let ok = true;
    note = "";
    try {
      await promise;
    } catch (e) {
      ok = false;
      note = String(e?.message ?? e);
    }
    changedAt = performance.now();
    await readAll();
    draw();
    return ok;
  }
  function save(change) {
    const id = shown();
    const state = states[id];
    state.prefs = { ...state.prefs, ...change };
    drawTool(id);
    return doing(invoke("set_tool_prefs", { id, prefs: state.prefs }));
  }
  function savePanelKey(value) {
    list.panel_key = value;
    drawList();
    return doing(invoke("set_tool_prefs", { id: "panel", prefs: value }));
  }
  const act = (what, value) => doing(invoke("tool_do", { id: shown(), what, value: value ?? null }));
  function switchTool(id, on) {
    if (states[id]) states[id].on = on;
    const t = list?.list.find((x) => x.id === id);
    if (t) t.on = on;
    draw();
    return doing(invoke("set_tool", { id, on }));
  }

  /** A button's value in the kind of thing the setting already is */
  const cast = (was, v) => (typeof was === "number" ? Number(v) : typeof was === "boolean" ? v === "true" : v);

  for (const [id, v] of [...Object.entries(VIEWS), ["tools", {}]]) {
    const root = $(`#page-${id}`);
    const with_ = () => ({ state: states[id], save, act, redraw: draw, root });
    root.addEventListener("click", (e) => {
      const b = e.target.closest("button");
      if (b?.dataset.switchTool) return void switchTool(id, b.getAttribute("aria-checked") !== "true");
      if (b?.dataset.keys) return keys.begin(b.dataset.keys);
      if (b?.dataset.unkeys) return void (b.dataset.unkeys === "panel" ? savePanelKey("") : save({ [b.dataset.unkeys]: "" }));
      if (id === "awake" || !states[id]?.prefs) return;
      if (b?.dataset.set) return void save({ [b.dataset.set]: cast(states[id].prefs[b.dataset.set], b.dataset.v) });
      if (b?.dataset.do) return void act(b.dataset.do, b.dataset.value && JSON.parse(b.dataset.value));
      v.click?.(e, with_());
    });
    root.addEventListener("change", (e) => {
      if (e.target.dataset.tool) return void switchTool(e.target.dataset.tool, e.target.checked);
      if (id === "awake" || !states[id]?.prefs) return;
      if (e.target.type === "checkbox" && e.target.name) return void save({ [e.target.name]: e.target.checked });
      v.change?.(e, with_());
    });
    root.addEventListener("keydown", (e) => states[id] && v.keydown?.(e, with_()));
  }

  // ---- the companions' pictures on the focus page: a round in 20 s, then its break ----
  const REDUCED = matchMedia("(prefers-reduced-motion: reduce)").matches;
  let last = 0;
  setInterval(() => {
    if (page() !== "focus" || document.hidden) return;
    const t = REDUCED ? 11 : performance.now() / 1000;
    const at = t % 27;
    const [phase, p] = at < 20 ? ["focus", at / 20] : ["break", (at - 20) / 7];
    for (const c of document.querySelectorAll("#page-focus [data-companion]")) if (c.offsetParent) drawCompanion(c, c.dataset.companion, t, phase, p, Math.min(0.2, t - last));
    last = t;
  }, 90);

  // ---- when to read ----
  let open = "";
  document.addEventListener("page-shown", () => {
    keys.end();
    VIEWS[open]?.leave?.();
    open = shown();
    note = "";
    if (open === "monitors" && list?.list.find((x) => x.id === "monitors")?.on) invoke("tool_do", { id: "monitors", what: "read" }).catch(() => {});
    draw();
    readAll();
  });
  setInterval(() => waiting || read(), 1000);
  // (the times in the status bar tick; with nothing running a slower look is plenty)
  let n = 0;
  setInterval(() => (list?.bar || page() === "tools" || ++n % 3 === 0) && readList(), 1000);
  addEventListener("focus", readAll);
  if (inApp) import("@tauri-apps/api/event").then(({ listen }) => listen("tools", readAll));
  readAll();
}
