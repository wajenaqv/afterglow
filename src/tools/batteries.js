// Settings → batteries (tools/batteries.rs): the wireless devices found, what
// each is called in the corner, and what happens when one is low.

import { MAC, act, esc, group, seg, status } from "./parts.js";

const says = (d) => `${d.rough ? "~" : ""}${d.level}%`;
const WARNS = { none: "you only see it when you rest in the corner", mark: "the corner keeps a small amber mark until you charge it: “mouse 9%”", pulse: "the mark, and the wallpaper glows amber once" };

export default {
  title: "batteries",
  intro: `How full your wireless devices are, in a corner of the desktop. Levels are read every few minutes while this is on, and stay on this computer.`,
  view({ prefs: p, now }) {
    const { devices, corner } = now;
    const low = devices.filter((d) => d.low && !p.hidden.includes(d.id));
    const where = corner?.replace("-", " ");
    return (
      status(
        low.length ? "warn" : devices.length ? "on" : "off",
        !now.found ? "looking for devices" : low.length ? `${low.map((d) => `${esc(d.name)} ${says(d)}`).join(" · ")}: low` : devices.length ? `${devices.length} device${devices.length === 1 ? "" : "s"}` : "no wireless devices found",
        where ? `rest the cursor in the ${where} corner of the desktop to see them` : "not in a corner yet",
        act("read again", "read"),
      ) +
      group("where", [{ l: "corner", s: where ? "" : "choose one and pick “batteries”", c: `<a href="#corners">${where ? `${where} · change it` : "choose a corner"} ›</a>` }]) +
      group(
        "your devices",
        [
          ...devices.map((d) => ({
            l: `<input type="text" class="t-name" data-device="${esc(d.id)}" value="${esc(d.name)}" maxlength="22" spellcheck="false" autocomplete="off" aria-label="name of ${esc(d.system)}" />`,
            s: `${esc(d.system)} · ${esc(d.via)}${d.ago ? ` · asleep or off, read ${d.ago}` : ""}`,
            c: `<span class="t-val">${says(d)}${d.charging ? " charging" : ""}</span><label class="t-tick"><input type="checkbox" data-shown="${esc(d.id)}" aria-label="${esc(d.name)} in the corner"${p.hidden.includes(d.id) ? "" : " checked"} /> in the corner</label>`,
          })),
          !devices.length && { l: now.found ? "none found" : "looking", s: "a device shows up here once it's on and AfterGlow can read its battery" },
          now.ask && { l: "a Logitech device was left alone", s: "macOS lets apps ask it for its battery only with Input Monitoring allowed. AfterGlow never reads what you type", c: act("allow", "allow") },
        ],
        devices.length ? "click a name to change it" : "",
      ) +
      group("when one runs low", [
        { l: "low is", c: seg("low", p.low, [10, 15, 20, 30].map((n) => [n, `${n}%`])) },
        { l: "then", s: WARNS[p.warn], c: seg("warn", p.warn, [["none", "nothing"], ["mark", "a mark"], ["pulse", "mark and pulse"]]) },
      ]) +
      `<p class="dim hint">${MAC ? "Reads Logitech and Bluetooth devices, AirPods, and game controllers." : "Reads Logitech and Bluetooth devices, and Xbox controllers (which only say full, medium or low, shown with a ~). AirPods and PlayStation controllers don't tell Windows theirs."}</p>`
    );
  },
  change(e, { state, save }) {
    const { device, shown } = e.target.dataset;
    const p = state.prefs;
    if (device) {
      const names = { ...p.names };
      if (e.target.value.trim()) names[device] = e.target.value.trim();
      else delete names[device];
      save({ names });
    } else if (shown) save({ hidden: e.target.checked ? p.hidden.filter((id) => id !== shown) : [...p.hidden, shown] });
  },
  keydown(e) {
    if (e.key === "Enter" && e.target.matches("[data-device]")) e.target.blur();
  },
};
