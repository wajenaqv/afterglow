// Settings → sound (tools/sound.rs): where sound plays, which apps play
// somewhere else, and the ways to switch without this page.

import { MAC, PC, SYSTEM, act, esc, group, status, step, tick } from "./parts.js";
import { keyField } from "./keys.js";

export default {
  title: "sound",
  changes: MAC ? ["which output your Mac plays on", "Off leaves it on the one you chose last"] : ["which output Windows and your apps play on", "Off drops the app rules and leaves every app on Windows' own choice"],
  intro: MAC ? "Choose where sound plays without digging through System Settings." : "Choose where sound plays without digging through Windows. Give an app its own output and only that app moves; everything else stays where it is.",
  view({ prefs: p, now, recording, taken }) {
    const name = (id) => p.outs.find((o) => o.id === id)?.name ?? "an output that's gone";
    const plugged = (id) => now.plugged.includes(id);
    const main = now.main && name(now.main);
    const moved = now.rules.filter((r) => r.running && r.plugged && r.out !== now.main);
    const free = now.playing.filter((a) => !p.rules.some((r) => r.app.toLowerCase() === a.app.toLowerCase()));
    return (
      status(now.trouble ? "warn" : main ? "on" : "off", main ? `playing on ${esc(main)}` : "nothing to play on", esc(now.trouble) || moved.map((r) => `${esc(r.name)} on ${esc(name(r.out))}`).join(" · ") || "every app plays here now") +
      group(
        "your outputs",
        p.outs.map((o) => ({
          l: `<button type="button" class="t-radio" data-do="choose" data-cmd="output" data-value="${esc(JSON.stringify(o.id))}" aria-pressed="${now.main === o.id}" aria-label="play on ${esc(o.name)}"${plugged(o.id) ? "" : " disabled"}>${now.main === o.id ? "●" : "○"}</button><input type="text" class="t-name" data-out="${esc(o.id)}" value="${esc(o.name)}" maxlength="24" spellcheck="false" autocomplete="off" aria-label="name of ${esc(o.system)}" />`,
          s: esc(o.system) + (plugged(o.id) ? "" : " · not plugged in"),
          c: `<label class="t-tick"><input type="checkbox" data-shown="${esc(o.id)}" aria-label="${esc(o.name)} in the lists"${o.hidden ? "" : " checked"} /> in the lists</label>`,
        })),
        "click a name to change it",
      ) +
      group("apps with their own output", now.rules_too === false ? [{ l: "an output per app", s: `only on Windows: ${SYSTEM} has no such setting. Everything on this ${PC} plays on the output above`, off: true }] : [
        ...p.rules.map((r, i) => {
          const live = now.rules.find((x) => x.app === r.app);
          return {
            l: esc(live?.name ?? r.app),
            s: plugged(r.out) ? (live?.running ? "" : "not playing now") : `${esc(name(r.out))} isn't plugged in: plays on ${esc(main ?? "the main output")} until it is`,
            c: step(esc(name(r.out)), `data-rule="${i}"`, `${live?.name ?? r.app} plays on`) + `<button type="button" data-drop="${i}" data-cmd="remove-rule" aria-label="remove ${esc(live?.name ?? r.app)}">×</button>`,
          };
        }),
        { l: "everything else", s: "follows the output you choose above", c: main ? `<span class="t-on">● ${esc(main)}</span>` : "" },
        {
          l: "add an app",
          s: "from what's playing now, or by name (as Task Manager has it: chrome.exe)",
          c: free.slice(0, 5).map((a) => `<button type="button" data-add="${esc(a.app)}" data-cmd="add-app">+ ${esc(a.name)}</button>`).join("") + `<input type="text" class="t-type" data-addname placeholder="name" maxlength="60" spellcheck="false" autocomplete="off" aria-label="an app's name" /><button type="button" data-addtyped data-cmd="add-app">+ add</button>`,
          wide: true,
          off: !p.outs.length,
        },
      ]) +
      group("switch without opening this", [
        { l: "the key", s: "hold and tap to go down the list, let go to switch; one quick tap goes back to the last one", c: keyField("key", p.key, recording, taken.includes("sound")) },
        { l: "on the now playing card", s: "rest on the output's line to open the list, then on one to choose it", c: tick("card", p.card) },
      ])
    );
  },
  click(e, { state, save, root }) {
    const p = state.prefs;
    const add = (app) => {
      const program = app.trim();
      if (!program || !p.outs.length) return;
      const file = /\.\w+$/.test(program) ? program : `${program}.exe`;
      if (p.rules.some((r) => r.app.toLowerCase() === file.toLowerCase())) return;
      // (another output than the main one, or the rule would change nothing)
      const out = p.outs.find((o) => o.id !== state.now.main && !o.hidden && state.now.plugged.includes(o.id)) ?? p.outs[0];
      save({ rules: [...p.rules, { app: file, out: out.id }] });
    };
    const t = e.target.closest("button");
    if (!t) return;
    if (t.dataset.rule) {
      const i = Number(t.dataset.rule);
      const at = p.outs.findIndex((o) => o.id === p.rules[i].out);
      const out = p.outs[(at + Number(t.dataset.step) + p.outs.length) % p.outs.length].id;
      save({ rules: p.rules.map((r, k) => (k === i ? { ...r, out } : r)) });
    } else if (t.dataset.drop) save({ rules: p.rules.filter((_, k) => k !== Number(t.dataset.drop)) });
    else if (t.dataset.add) add(t.dataset.add);
    else if ("addtyped" in t.dataset) {
      const field = root.querySelector("[data-addname]");
      add(field.value);
      field.value = "";
    }
  },
  change(e, { state, save }) {
    const { out, shown } = e.target.dataset;
    if (!out && !shown) return;
    const outs = state.prefs.outs.map((o) => (o.id === out ? { ...o, name: e.target.value } : o.id === shown ? { ...o, hidden: !e.target.checked } : o));
    save({ outs });
  },
  keydown(e, { root }) {
    if (e.key !== "Enter") return;
    if (e.target.matches("[data-addname]")) root.querySelector("[data-addtyped]").click();
    else if (e.target.matches("[data-out]")) e.target.blur();
  },
};
