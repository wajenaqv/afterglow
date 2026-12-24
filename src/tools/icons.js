// Settings → icons (tools/icons.rs): the desktop's icons hidden until you need
// them: Windows' own switch, or on a Mac the wallpaper laid over them.

import { MAC, act, group, seg, status, tick } from "./parts.js";
import { words } from "../shortcutspage.js";
import { keyField } from "./keys.js";

export default {
  title: "desktop icons",
  changes: [MAC ? "whether your desktop's icons can be seen" : "Windows' “show desktop icons” switch", "Off shows your icons again"],
  intro: MAC
    ? "A clean wallpaper until you need a file. AfterGlow lays the wallpaper over your icons (and desktop widgets), so nothing about them changes."
    : "A clean wallpaper until you need a file. AfterGlow flips Windows' own “show desktop icons” switch, so your icons and their places never change.",
  view({ prefs: p, now, recording, taken }) {
    const how = { rest: `rest the cursor on the ${MAC ? "right" : "left"} of the desktop, clear of any window`, click: "click the bare desktop", key: p.key ? `press ${words(p.key)}` : "choose a key below" }[p.back];
    return (
      status("on", now?.showing ? "icons showing" : "icons hidden", `${how} to see them`, act(now?.showing ? "hide them" : "show them", "toggle")) +
      group("bring them back", [
        { l: "how", c: seg("back", p.back, [["rest", "rest the cursor"], ["click", "click the desktop"], ["key", "a key"]]) },
        p.back === "rest" && { l: "rest for", c: seg("rest_ms", p.rest_ms, [[300, "0.3 s"], [500, "0.5 s"], [1000, "1 s"]]) },
        p.back === "key" && { l: "the key", c: keyField("key", p.key, recording, taken.includes("icons")) },
        { l: "while you drag a file", s: "so you can drop it on the desktop", c: tick("drag", p.drag) },
      ]) +
      group("hide them again", [{ l: "after the cursor leaves", c: seg("again", p.again, [[10, "10 s"], [30, "30 s"], [60, "1 min"], [0, "never"]]) }])
    );
  },
};
