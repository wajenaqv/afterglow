// The keys of the tools: a field that shows a shortcut and, clicked, records
// a new one, as Settings → general → shortcuts does (shortcutspage.js).

import { keysOf, words } from "../shortcutspage.js";
import { esc } from "./parts.js";

const MAC = /Mac/.test(navigator.userAgent);
let held = ""; // the modifiers held down while recording

/** `recording`: the setting being recorded now ("" = none) */
export function keyField(key, keys, recording, taken = false) {
  const on = recording === key;
  const text = on ? (held ? `${words(held, MAC)}+…` : "press the keys… (Esc: leave it)") : keys ? words(keys, MAC) : "not set";
  return `<span class="t-keyrow"><button type="button" class="keys-field${on ? " recording" : keys ? " set" : ""}" data-keys="${key}" data-cmd="keys">${esc(text)}</button>${keys && !on ? `<button type="button" class="keys-clear ghost" data-unkeys="${key}" data-cmd="no-keys" aria-label="clear these keys">clear</button>` : ""}${taken && !on ? `<small class="t-warn">used by something else, so not working</small>` : ""}</span>`;
}

/** Records keys for one setting at a time. `redraw`, then `done(key, keys)` */
export function recorder({ invoke, redraw, done, say }) {
  let key = "";
  const listen = (on) => invoke("shortcuts_listen", { on }).catch(() => {});
  async function end(keys) {
    const was = key;
    if (!was) return;
    key = held = "";
    await listen(false);
    if (keys !== undefined) done(was, keys);
    redraw();
  }
  addEventListener(
    "keydown",
    (e) => {
      if (!key) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") return void end();
      const { mods, keys, ok } = keysOf(e);
      if (!keys) {
        held = mods.join("+");
        return redraw();
      }
      if (!ok) {
        held = "";
        redraw();
        return say(`A shortcut is one key together with Ctrl, Alt or the ${MAC ? "Command" : "Windows"} key.`);
      }
      end(keys);
    },
    true,
  );
  addEventListener("keyup", (e) => {
    if (!key) return;
    held = keysOf(e).mods.join("+");
    redraw();
  }, true);
  addEventListener("blur", () => end());
  document.addEventListener("pointerdown", (e) => key && !e.target.closest(".keys-field") && end());
  return {
    get now() {
      return key;
    },
    begin(which) {
      if (key) return;
      key = which;
      held = "";
      say("");
      listen(true);
      redraw();
    },
    end,
  };
}
