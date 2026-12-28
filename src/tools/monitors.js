// Settings → monitors (tools/monitors.rs): the monitors' own brightness,
// colour, volume and input, modes that set them all, and dimming at night.

import { MAC, act, ask, bar, barLevel, esc, group, many, row, seg, status, step, tick } from "./parts.js";
import { keyField } from "./keys.js";

const CURVE = "▁▂▃▄▅▆▇█";
const wrap = (v, n) => ((v % n) + n) % n;
/** which monitors show their other settings, and the input waiting for a yes */
const open = new Set();
let asking = null;

function monitor(m, i) {
  const bars = (what, level, why, label) => ({
    l: label,
    s: esc(why),
    c: bar(level, `data-bar="${what}" data-mon="${esc(m.key)}"`, `${m.name}: ${label}`, !!why) + `<span class="t-num">${level}%</span>`,
    off: !!why,
    sub: true,
  });
  const veiled = m.level < 0;
  const more = open.has(m.key);
  const rows = [
    {
      l: `monitor ${i + 1} · ${esc(m.name)}`,
      s: m.level_why ? esc(m.level_why) : `${m.size} · ${m.answers === true ? "brightness" : m.answers === false ? MAC ? "doesn't answer over its cable or port: only the black veil" : "doesn't answer over its cable: only the black veil" : "asking it…"}`,
      c:
        `<span class="t-dimmable${m.level_why ? " t-off" : ""}">${bar(m.level, `data-bar="level" data-mon="${esc(m.key)}"`, `${m.name}: brightness`, !!m.level_why)}</span><span class="t-num">${veiled ? "veil" : `${m.level}%`}</span>` +
        (m.answers === true ? `<button type="button" class="small" data-more="${esc(m.key)}" data-cmd="more" aria-expanded="${more}">${more ? "less" : "more"}</button>` : ""),
    },
  ];
  if (m.answers === true && more) {
    if (m.contrast != null) rows.push(bars("contrast", m.contrast, m.contrast_why, "contrast"));
    if (m.colours.length)
      rows.push({
        l: "colour",
        s: esc(m.colour_why),
        c: `<div class="seg" role="group" aria-label="${esc(m.name)}: colour">${m.colours.map(([v, w]) => `<button type="button" data-do="colour" data-cmd="colour ${esc(w)}" data-value="${esc(JSON.stringify({ key: m.key, to: v }))}" aria-pressed="${v === m.colour}">${esc(w)}</button>`).join("")}</div>`,
        off: !!m.colour_why,
        sub: true,
      });
    if (m.volume != null) rows.push({ ...bars("volume", m.volume, m.volume_why, "volume"), s: esc(m.volume_why) || "its own speakers or headphone jack" });
    if (m.inputs.length > 1) rows.push({ l: "input", s: "asks first: this screen goes to whatever is plugged in there", c: step(esc(m.inputs.find((x) => x[0] === m.input)?.[1] ?? "?"), `data-input="${esc(m.key)}"`, `${m.name}: input`), sub: true });
    if (rows.length === 1) rows.push({ l: "nothing more", s: "this monitor only lets its brightness be changed", sub: true });
  }
  return rows.map(row).join("");
}

export default {
  title: "monitors",
  changes: ["your monitors' own settings", "Off puts back the brightness and colour they had before"],
  intro: "Your monitors' own settings, without their buttons. AfterGlow asks each monitor over its cable (DDC/CI) and checks what it really did after every change." + (MAC ? " The built-in screen has its brightness only. Some ports and adapters don't carry the messages, and on an Intel Mac no external monitor hears them: those get a black veil instead." : ""),
  view({ prefs: p, now, recording, taken }) {
    const list = now.monitors;
    const answer = list.filter((m) => m.answers === true).length;
    const night = now.night;
    const sub = [list.map((m, i) => `monitor ${i + 1} ${m.level < 0 ? "under the veil" : `at ${m.level}%`}`).join(" · "), night && (night.now ? `dimmed until ${night.to}` : `dims to ${p.night_level}% at ${night.from}`)].filter(Boolean).join(" · ");
    const asked = asking && list.find((m) => m.key === asking.key);
    const off = p.night === "off";
    return (
      status(list.length ? "on" : "off", answer ? `${many(answer, "monitor")} answer${answer === 1 ? "s" : ""}` : list.some((m) => m.answers == null) ? "asking your monitors…" : "no monitor answers", sub) +
      (asked
        ? ask(`switch ${esc(asked.name)} to ${esc(asking.name)}?`, "it will show whatever is plugged in there. If that's nothing, use the monitor's own buttons to come back", `<button type="button" class="use" data-switch data-cmd="input">switch</button><button type="button" data-cancel data-cmd="cancel">cancel</button>`)
        : "") +
      group("monitors", [...list.map(monitor), list.length > 1 && { l: "move together", s: "brightness keeps the difference between them", c: tick("together", p.together) }, now.last && { l: `<span class="dim">last change:</span> ${esc(now.last)}`, c: act("take that back", "undo") }]) +
      group("modes", [
        {
          l: "one click sets every monitor",
          s: "brightness and colour; also in the tools panel",
          c: `<div class="seg" role="group" aria-label="mode">${p.modes.map((m) => `<button type="button" data-do="mode" data-cmd="mode ${esc(m.name)}" data-value="${esc(JSON.stringify(m.name))}" aria-pressed="${p.mode === m.name}">${esc(m.name)}</button>`).join("")}</div>`,
          off: !list.length,
        },
        { l: "make a mode from how they are now", s: "the name of a mode you have changes that one", c: `<input type="text" class="t-type" data-modename placeholder="name" maxlength="16" spellcheck="false" autocomplete="off" aria-label="the mode's name" /><button type="button" data-make data-cmd="new-mode">+ mode</button>`, off: !list.length },
        p.mode && { l: `<span class="dim">remove “${esc(p.mode)}”</span>`, c: act("remove", "drop", p.mode) },
      ]) +
      group(
        "with the day",
        [
          { l: "dim at night", c: seg("night", p.night, [["off", "off"], ["sun", "sunset to sunrise"], ["mine", "my times"]]) },
          p.night === "mine" && { l: "from, until", c: step(`${String(p.from).padStart(2, "0")}:00`, 'data-hours="from"', "from") + step(`${String(p.to).padStart(2, "0")}:00`, 'data-hours="to"', "until") },
          {
            l: `<div class="t-dayb"><div class="t-day" role="img" aria-label="monitor 1's brightness through the day">${now.curve.map((v, h) => `<span${h === now.hour ? ' class="now"' : ""}>${CURVE[Math.max(0, Math.min(7, Math.floor((v / 100) * 8)))]}</span>`).join("")}</div><div class="t-hours" aria-hidden="true"><span>0</span><span>6</span><span>12</span><span>18</span><span>24</span></div></div>`,
            c: `<span class="dim">night</span> ${step(`${p.night_level}%`, "data-night", "night level")}`,
            off,
          },
          { l: "warmer at night", s: "the monitor's own colour temperature, not a filter over the picture", c: tick("warm", p.warm), off },
          { l: "fade over", c: seg("fade", p.fade, [[20, "20 min"], [60, "1 hour"], [120, "2 hours"]]), off },
        ],
        "sunset from your time zone, no location asked",
      ) +
      group("feel", [
        { l: "a line on the edge when brightness changes", s: "along the bottom of that monitor, its length the level, fading out", c: tick("line", p.line) },
        { l: "darker than the monitor goes", s: "a black veil below the lowest level, for late nights", c: tick("veil", p.veil) },
        { l: "brighter", s: "for the monitor the cursor is on", c: keyField("brighter", p.brighter, recording, taken.includes("brighter")) },
        { l: "dimmer", c: keyField("dimmer", p.dimmer, recording, taken.includes("dimmer")) },
      ])
    );
  },
  click(e, { state, save, act, redraw, root }) {
    const p = state.prefs;
    const lit = e.target.closest("[data-lv]");
    if (lit) {
      const { bar: what, mon: key } = lit.parentElement.dataset;
      const m = state.now.monitors.find((x) => x.key === key);
      // (past nothing lit, the veil, where it's on)
      const to = what === "level" && m.level <= 0 && lit.dataset.lv === "10" ? (m.level < 0 ? 10 : m.lowest < 0 ? -40 : 10) : barLevel(Number(lit.dataset.lv), m[what]);
      return act(what, { key, to });
    }
    const t = e.target.closest("button");
    if (!t) return;
    const by = Number(t.dataset.step);
    if (t.dataset.more) {
      if (!open.delete(t.dataset.more)) open.add(t.dataset.more);
      redraw();
    } else if (t.dataset.input) {
      const m = state.now.monitors.find((x) => x.key === t.dataset.input);
      const from = asking?.key === m.key ? asking.to : m.input;
      const next = m.inputs[wrap(m.inputs.findIndex((x) => x[0] === from) + by, m.inputs.length)];
      asking = next[0] === m.input ? null : { key: m.key, to: next[0], name: next[1] };
      redraw();
    } else if ("switch" in t.dataset || "cancel" in t.dataset) {
      if ("switch" in t.dataset) act("input", { key: asking.key, to: asking.to });
      asking = null;
      redraw();
    } else if (t.dataset.hours) save({ [t.dataset.hours]: wrap(p[t.dataset.hours] + by, 24) });
    else if ("night" in t.dataset && by) save({ night_level: Math.max(0, Math.min(100, p.night_level + by * 5)) });
    else if ("make" in t.dataset) {
      const field = root.querySelector("[data-modename]");
      act("make", field.value).then((ok) => ok && (field.value = ""));
    }
  },
  keydown(e, { state, act, root }) {
    if (e.key === "Enter" && e.target.matches("[data-modename]")) return root.querySelector("[data-make]").click();
    const box = e.target.closest("[data-bar]");
    const by = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1 }[e.key];
    if (!box || !by) return;
    e.preventDefault();
    const { bar: what, mon: key } = box.dataset;
    const m = state.now.monitors.find((x) => x.key === key);
    act(what, { key, to: Math.max(what === "level" ? m.lowest : 0, Math.min(100, m[what] + by * 10)) });
  },
  leave() {
    asking = null;
  },
};
