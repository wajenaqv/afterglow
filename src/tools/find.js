// Settings → find cursor (tools/find.rs): the light closes in on the cursor
// and fades.

import { act, group, seg, status, tick } from "./parts.js";

const HOW = { ctrl: "press Ctrl twice", shake: "shake the mouse", both: "press Ctrl twice or shake the mouse" };

export default {
  title: "find cursor",
  intro: "Lost the cursor across your screens? The light closes in on it, then fades.",
  view({ prefs: p }) {
    return (
      status("on", "ready", HOW[p.when], act("try it", "show", undefined, { main: true })) +
      group("", [
        { l: "find it when you", c: seg("when", p.when, [["ctrl", "press Ctrl twice"], ["shake", "shake"], ["both", "both"]]) },
        { l: "look", c: seg("look", p.look, ["rings", "spotlight", "crosshair"].map((v) => [v, v])) },
        { l: "colour", c: seg("colour", p.colour, [["wallpaper", "wallpaper"], ["green", "AfterGlow green"], ["white", "white"]]) },
        { l: "size", c: seg("size", p.size, ["small", "medium", "large"].map((v) => [v, v])) },
        { l: "over windows too", s: p.over ? "above every window except fullscreen games" : "only where the desktop shows", c: tick("over", p.over) },
      ])
    );
  },
};
