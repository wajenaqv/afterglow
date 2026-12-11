// Settings → corners, DeskPet's options (deskpet.rs set_deskpet): which pet
// it is, when it shows (always, or only while the cursor is in its corner)
// and whether it steps out above the windows for an unanswered question
// (petpop.rs; Windows only, so hidden on a Mac). Saved as you click. Where the pet is (and whether it's on at
// all) is the corners page's (cornerspage.js).

import { attempt } from "./powerpage.js";

const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];
export const PET_DEFAULTS = { on: false, pet: "cat", corner: "bottom-right", show: "always", step_out: true };

/** changed(prefs): after each change (the corners preview redraws).
 * Returns { show(saved), get(), set(prefs) }. */
export function startPet({ invoke, changed = () => {} }) {
  const page = $('.cn-panel[data-for="pet"]');
  const note = $("#pet-note");
  let cfg = { ...PET_DEFAULTS };
  let changedAt = -Infinity;

  function paint() {
    for (const b of $$("[data-pet]", page)) b.setAttribute("aria-pressed", String(String(cfg[b.dataset.pet]) === b.dataset.v));
  }
  if (/Mac/.test(navigator.userAgent)) for (const el of $$("[data-pet-windows]", page)) el.hidden = true;
  $("#pet-try").addEventListener("click", () => attempt(invoke("try_petpop"), () => {}, note));

  page.addEventListener("click", (e) => {
    const b = e.target.closest("[data-pet]");
    if (!b) return;
    changedAt = performance.now();
    const before = cfg;
    // (step_out is yes or no, the others a word)
    const v = b.dataset.v;
    cfg = { ...cfg, [b.dataset.pet]: v === "true" ? true : v === "false" ? false : v };
    paint();
    changed(cfg);
    // on and corner are the corners page's: the app keeps its own
    attempt(invoke("set_deskpet", { deskpet: cfg }), () => ((cfg = before), paint(), changed(cfg)), note);
  });

  return {
    get: () => cfg,
    // the corners page moved it or switched it on or off (already saved)
    set(prefs) {
      cfg = { ...cfg, ...prefs };
    },
    show(saved) {
      // coming to the front reloads settings: not over a change just made
      if (performance.now() - changedAt < 1000) return;
      cfg = { ...PET_DEFAULTS, ...(saved ?? {}) };
      paint();
    },
  };
}
