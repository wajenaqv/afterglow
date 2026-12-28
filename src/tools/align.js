// Settings → align (tools/align.rs): one line across the monitors, moved until
// it's straight on the desk, then saved as the system's own layout.

import { MAC, SYSTEM, act, group, status, tick } from "./parts.js";

const where = (top) => (top ? `${Math.abs(top)} ${MAC ? "points" : "px"} ${top < 0 ? "higher" : "lower"} than monitor 1` : "level with monitor 1");

export default {
  title: "align monitors",
  changes: [`where ${SYSTEM} thinks your monitors stand`, `Off puts back the layout ${SYSTEM} had before`],
  intro: `Monitors of different sizes never line up by themselves: the cursor jumps up or down when it crosses. Draw one line across them, move it until it looks straight on your desk, and AfterGlow tells ${SYSTEM} where the other monitor really is.`,
  view({ prefs, now }) {
    if (!now || now.monitors < 2) return status("off", "one monitor", "there's nothing to line it up with");
    const moved = now.others.filter((o) => o.moved);
    const top = now.others.map((o) => `monitor ${o.n} is ${where(o.top)}`).join(" · ");
    const line = moved.length
      ? status("warn", "not saved yet", now.others.filter((o) => o.moved).map((o) => `monitor ${o.n} would be ${where(o.top)}`).join(" · "), act("save", "save", undefined, { main: true }))
      : status(now.changed ? "on" : "off", now.changed ? "saved" : `as ${SYSTEM} has it`, top);
    return (
      line +
      group("line them up", [
        { l: "the line across your monitors", s: "drawn on the wallpaper, so move your windows aside to see it", c: tick("line", prefs.line) },
        ...now.others.map((o) => ({
          l: `move monitor ${o.n}'s line`,
          s: `${o.size} · or drag the line on the desktop`,
          c: `<span class="t-keys" tabindex="0" role="group" aria-label="move monitor ${o.n}'s line: up and down keys, 10 at a time with shift" data-nudge="${o.n}">${[["▲▲", -10], ["▲", -1], ["▼", 1], ["▼▼", 10]].map(([w, by]) => act(w, "move", { n: o.n, by }, { label: `${Math.abs(by)} px ${by < 0 ? "up" : "down"}` })).join("")}</span>`,
          off: !prefs.line,
        })),
        { l: `save to ${SYSTEM}`, s: MAC ? "the same as dragging the monitor in System Settings → Displays → Arrange, to the point" : "the same as dragging the monitor in Windows' display settings, to the pixel", c: act("save", "save"), off: !moved.length },
        now.changed && { l: "put it back", s: `the layout ${SYSTEM} had before you saved here`, c: act("put it back", "back") },
      ])
    );
  },
  // ↑ ↓ while the arrows have the focus (shift: 10 at a time)
  keydown(e, { act }) {
    const box = e.target.closest("[data-nudge]");
    const by = { ArrowUp: -1, ArrowDown: 1 }[e.key];
    if (!box || !by) return;
    e.preventDefault();
    act("move", { n: Number(box.dataset.nudge), by: by * (e.shiftKey ? 10 : 1) });
  },
};
