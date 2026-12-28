// Settings → focus (tools/focus.rs): rounds and breaks, how they show, and
// what waits meanwhile.

import { act, group, many, seg, status, tick } from "./parts.js";
import { keyField } from "./keys.js";
import { COMPANIONS } from "../companions.js";

const HOW = {
  edge: "its own segment at the bottom of the screen, filling as the round goes, like a running job",
  companion: "made only for focus, in a corner of the wallpaper: pick one below",
  pet: "the time in the desk pet's bubble",
  corner: "the time where the corner clock would be",
};

export default {
  title: "focus",
  key: true,
  intro: "A focus round is a job you start on purpose. Messages wait for the break, and a round ends with light, never a sound.",
  view({ prefs: p, now, recording, taken }) {
    const r = now?.round;
    const line = !r
      ? status("off", "not focusing", `${p.minutes} min rounds, ${p.rest} min breaks`, act("start a focus", "start", undefined, { main: true }))
      : r.running
        ? status("on", `${r.phase} · <span class="t-big">${r.left}</span>`, `round ${r.round} of 4${r.held ? ` · ${many(r.held, "message")} waiting for the break` : ""}`, act("pause", "pause") + act("stop", "stop"))
        : status("warn", `paused · ${r.left}`, `round ${r.round} of 4`, act("go on", "go", undefined, { main: true }) + act("stop", "stop"));
    const lengths = (list, now) => (list.includes(now) ? list : [...list, now].sort((a, b) => a - b)).map((n) => [n, `${n} min`]);
    return (
      line +
      group("timer", [
        { l: "focus for", c: seg("minutes", p.minutes, lengths([25, 45, 60], p.minutes)) },
        { l: "break for", c: seg("rest", p.rest, lengths([5, 10, 15], p.rest)) },
        { l: "long break", s: "15 min", c: seg("long", p.long, [["true", "after 4 rounds"], ["false", "never"]]) },
      ]) +
      group("how it shows", [
        { l: "while it runs", s: HOW[p.shows], c: seg("shows", p.shows, [["edge", "the edge"], ["companion", "a companion"], ["pet", "the desk pet"], ["corner", "a corner"]]) },
        p.shows === "pet" && !now?.pet && { l: `<span class="t-warn">no desk pet is out</span>`, s: `put one in a corner first, in <a href="#corners">corners</a>; until then it shows on the edge` },
        p.shows === "companion" && {
          l: `<div class="t-comps" role="group" aria-label="companion">${COMPANIONS.map(([id, says]) => `<button type="button" class="t-comp" data-set="companion" data-v="${id}" aria-pressed="${p.companion === id}"><canvas data-companion="${id}" width="420" height="300" aria-hidden="true"></canvas><b>${id}</b><small>${says}</small></button>`).join("")}</div>`,
          wide: true,
        },
        { l: "glow along the edge when a round ends", s: "a companion or a pet also shows the break itself", c: `${act("try it", "end")} ${tick("glow", p.glow)}` },
        { l: "a desk pet meanwhile", s: "in any corner, whatever shows the time", c: seg("pet", p.pet, [["headphones", "headphones on"], ["watching", "watching"], ["asleep", "asleep"], ["none", "no change"]]) },
      ]) +
      group("while you focus", [
        { l: "hold messages until the break", s: "lanterns and pulses wait, then arrive together. Jobs that need you still show", c: tick("hold", p.hold) },
        { l: "keep the computer awake", c: tick("awake", p.awake) },
        { l: "start one from", s: "the tools panel, or this key (again to pause)", c: keyField("key", p.key, recording, taken.includes("focus")) },
      ])
    );
  },
};
