// Settings → screen tests (tools/screentests.rs): plain pictures that show
// what a monitor gets wrong.

import { act, group, many, seg, status } from "./parts.js";

const TESTS = [
  ["pixels", "dead pixels", "plain colours, one after another: look for a dot that doesn't match, and click it to mark it"],
  ["bleed", "backlight bleed", "all black: light leaking in at the edges. Dim the room first"],
  ["even", "even light", "five greys: darker patches, stripes or a tint to one side"],
  ["bands", "smooth shades", "dark to light: it should look like one slope, not steps"],
  ["ghosts", "burn-in", "for OLED: grey and red, where a taskbar or a game's score stays as a shadow"],
];

export default {
  title: "screen tests",
  intro: "Is it the screen or your eyes? Plain pictures that show what a monitor gets wrong. Good for a new monitor while you can still return it, and for checking an OLED now and then.",
  view({ prefs: p, now }) {
    const r = now?.running;
    const marks = now?.marks ?? [];
    const n = marks.reduce((a, b) => a + b, 0);
    const line = r
      ? status("on", `${r.name} · ${r.step} of ${r.of}`, "space or → next · ← back · Esc ends it", act("next", "next", undefined, { main: true }) + act("stop", "stop"))
      : status(n ? "warn" : "off", n ? `${many(n, "dot")} marked` : "nothing marked", n ? marks.map((m, i) => m && `${m} on monitor ${i + 1}`).filter(Boolean).join(" · ") : "run a test and look closely", n ? act("clear", "clear") : "");
    return (
      line +
      group("tests", TESTS.map(([id, l, s]) => ({ l, s, c: act(r?.id === id ? "again" : "start", id, undefined, { label: `${l}: start` }) }))) +
      (marks.length > 1 ? group("options", [{ l: "test on", s: "the others go on as usual", c: seg("on", p.on, [...marks.map((_, i) => [String(i + 1), `monitor ${i + 1}`]), ["all", marks.length === 2 ? "both" : "all"]]) }]) : "")
    );
  },
};
