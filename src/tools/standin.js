// The tools in a plain browser (bun run dev): a made-up computer with two
// monitors and three outputs, so their pages and the panel can be designed
// there. The settings are kept with the stand-in's others (main.js standIn).

const IDS = ["align", "awake", "batteries", "find", "focus", "icons", "monitors", "tests", "sound"];
const CHANGES = ["align", "awake", "icons", "monitors", "sound"];
const DEFAULTS = {
  align: { line: true },
  awake: null,
  batteries: { names: {}, hidden: [], low: 15, warn: "mark" },
  find: { when: "both", look: "rings", colour: "green", size: "medium", over: true },
  focus: { minutes: 25, rest: 5, long: true, shows: "edge", companion: "decode", glow: true, pet: "headphones", hold: true, awake: true, key: "Ctrl+Alt+KeyF" },
  icons: { back: "rest", rest_ms: 500, key: "Ctrl+Alt+KeyD", drag: true, again: 30 },
  monitors: { together: false, modes: ["day", "night", "game", "reading"].map((name, i) => ({ name, level: [70, 30, 90, 50][i], kelvin: 6500, each: {} })), mode: "", night: "off", from: 22, to: 7, night_level: 30, warm: true, fade: 60, line: true, veil: false, brighter: "Ctrl+Alt+ArrowUp", dimmer: "Ctrl+Alt+ArrowDown" },
  tests: { on: "all" },
  sound: {
    outs: [["phones", "Headphones (USB Audio Device)", "headphones"], ["desk", "Speakers (Realtek Audio)", "desk speakers"], ["tv", "LG TV (NVIDIA High Definition Audio)", "lg tv"]].map(([id, system, name]) => ({ id, system, name, hidden: false })),
    rules: [{ app: "Overwatch.exe", out: "phones" }],
    key: "Ctrl+Alt+KeyS",
    card: true,
  },
};

const live = {
  rows: 0, saved: true, changed: false, showing: false, main: "desk", picked: null, running: null, marks: [0, 0], round: null, timer: null, last: null,
  monitors: [
    { key: "a", name: "DELL U2723", size: "2560 × 1440", answers: true, level: 70, lowest: 0, contrast: 75, volume: 40, colour: 5, colours: [[4, "5000 K"], [5, "6500 K"], [8, "9300 K"]], input: 15, inputs: [[15, "DisplayPort 1"], [17, "HDMI 1"], [18, "HDMI 2"]] },
    { key: "b", name: "LG 24MP", size: "1080 × 1920", answers: true, level: 40, lowest: 0, contrast: 70, contrast_why: "held by the monitor's picture mode: set it to Custom in its own menu", volume: null, colour: null, colours: [], input: null, inputs: [] },
  ],
};
const DEVICES = [
  { id: "m", system: "PRO X2 SUPERSTRIKE", kind: "mouse", level: 9, via: "Logitech receiver" },
  { id: "h", system: "WH-1000XM5", kind: "headset", level: 41, via: "Bluetooth" },
  { id: "c", system: "Xbox controller 1", kind: "controller", level: 60, rough: true, ago: "2 h ago", via: "Xbox wireless" },
];
const TESTS = { pixels: ["dead pixels", 5], bleed: ["backlight bleed", 1], even: ["even light", 5], bands: ["smooth shades", 4], ghosts: ["burn-in", 2] };
const clock = (ms) => `${String(Math.floor(ms / 60000)).padStart(2, "0")}:${String(Math.floor(ms / 1000) % 60).padStart(2, "0")}`;
const names = { find: "find cursor", tests: "screen tests" };

/** undefined: not one of the tools' commands. `s`: the stand-in's settings, `save()` keeps them */
export function toolsStandIn(cmd, a, s, save) {
  const t = (s.tools ??= { on: {} });
  const isOn = (id) => t.on[id] ?? ["find", "focus"].includes(id);
  const prefs = (id) => ({ ...DEFAULTS[id], ...(t[id] ?? {}) });
  const left = (r) => clock(r.running ? Math.max(0, r.end - Date.now()) : r.left);
  const focus = () => ({ round: live.round && { phase: "focus", left: left(live.round), running: live.round.running, round: 1, held: 2 }, timer: live.timer && { name: live.timer.name, left: clock(Math.max(0, live.timer.end - Date.now())) }, pet: !!s.deskpet?.on });
  const top = live.rows - 120;
  const batteries = () => {
    const p = prefs("batteries");
    return DEVICES.map((d) => ({ rough: false, charging: false, ago: "", ...d, name: p.names[d.id] ?? d.kind, low: !d.ago && d.level <= p.low }));
  };
  const state = {
    batteries: () => ({ found: true, devices: batteries(), corner: Object.entries(s.hover?.corners ?? {}).find(([, t]) => t === "batteries")?.[0] ?? null, ask: /Mac/.test(navigator.userAgent) }),
    align: () => ({ monitors: 2, others: [{ n: 2, size: "1080 × 1920", row: 720 + live.rows, moved: !live.saved, top }], saved: live.saved, changed: live.changed }),
    focus,
    icons: () => ({ showing: live.showing }),
    monitors: () => ({ monitors: live.monitors, last: live.last, curve: Array.from({ length: 24 }, (_, h) => (prefs("monitors").night !== "off" && (h >= 21 || h < 7) ? prefs("monitors").night_level : h === 20 ? 50 : 70)), hour: new Date().getHours(), night: prefs("monitors").night === "off" ? null : { now: false, from: "21:04", to: "06:51" } }),
    tests: () => ({ running: live.running, marks: live.marks }),
    sound: () => ({ rules_too: !/Mac/.test(navigator.userAgent), main: live.main, plugged: ["phones", "desk"], playing: [{ app: "Spotify.exe", name: "Spotify" }, { app: "Overwatch.exe", name: "Overwatch" }], rules: prefs("sound").rules.map((r) => ({ ...r, name: r.app.replace(/\.\w+$/, ""), running: r.app === "Overwatch.exe", plugged: r.out !== "tv" })), trouble: null, order: ["desk", "phones"] }),
  };
  const word = (id) =>
    ({
      align: () => ["", false],
      batteries: () => ["mouse 9%", false],
      awake: () => [s.awakeNow && s.awakeNow !== "off" ? "42 min" : "", true],
      focus: () => [live.round ? left(live.round) : "", !!live.round],
      icons: () => [live.showing ? "showing" : "hidden", false],
      monitors: () => [live.monitors.map((m) => m.level).join(" · "), false],
      tests: () => [live.running ? "testing" : "", !!live.running],
      sound: () => [prefs("sound").outs.find((o) => o.id === live.main).name.split(" ")[0], false],
    })[id]?.() ?? ["", false];
  const start = (minutes) => (live.round = { running: true, end: Date.now() + minutes * 60000 });

  switch (cmd) {
    case "batteries_corner":
      return { list: isOn("batteries") ? batteries().filter((d) => !prefs("batteries").hidden.includes(d.id)) : [], status: "", warn: prefs("batteries").warn };
    case "tools_state": {
      const bar = [live.round && `focus ${left(live.round)}`, live.timer && `${live.timer.name || "timer"} ${focus().timer.left}`].filter(Boolean).join(" · ");
      return { list: IDS.map((id) => ({ id, on: isOn(id), changes: CHANGES.includes(id), text: isOn(id) ? word(id)[0] : "", live: isOn(id) && word(id)[1] })), bar, panel_key: t.panel_key ?? "Ctrl+Alt+KeyT", mac: false };
    }
    case "tool_state":
      return structuredClone({ id: a.id, on: isOn(a.id), changes: CHANGES.includes(a.id), prefs: DEFAULTS[a.id] && prefs(a.id), now: state[a.id]?.() ?? null, taken: [] });
    case "set_tool":
      t.on[a.id] = a.on;
      if (a.id === "focus" && !a.on) live.round = null;
      if (a.id === "batteries" && !a.on && s.hover?.corners) for (const [c, t] of Object.entries(s.hover.corners)) if (t === "batteries") delete s.hover.corners[c];
      save();
      return null;
    case "set_tool_prefs":
      if (a.id === "panel") t.panel_key = a.prefs;
      else t[a.id] = a.prefs;
      save();
      return null;
    case "tool_do": {
      const { id, what, value: v } = a;
      if (id === "align") {
        if (what === "move") (live.rows += v.by), (live.saved = false);
        else (live.saved = true), (live.changed = what === "save");
        if (what === "back") live.rows = 0;
      } else if (id === "focus") {
        if (what === "start") start(prefs("focus").minutes);
        else if (what === "stop") live.round = null;
        else if (what === "pause") live.round = { running: false, left: live.round.end - Date.now() };
        else if (what === "go") live.round = { running: true, end: Date.now() + live.round.left };
      } else if (id === "icons") live.showing = !live.showing;
      else if (id === "tests") live.running = what === "stop" || what === "clear" ? null : what === "next" ? { ...live.running, step: Math.min(live.running.of, live.running.step + 1) } : { id: what, name: TESTS[what][0], step: 1, of: TESTS[what][1] };
      else if (id === "sound") live.main = v;
      else if (id === "monitors") {
        const p = prefs("monitors");
        const m = live.monitors.find((x) => x.key === v?.key);
        if (what === "mode") (t.monitors = { ...p, mode: v }), live.monitors.forEach((x) => (x.level = p.modes.find((y) => y.name === v).level));
        else if (what === "make") {
          if (!v.trim()) throw "give it a name";
          t.monitors = { ...p, mode: v, modes: [...p.modes, { name: v, level: live.monitors[0].level, kelvin: 6500, each: {} }] };
        } else if (what === "drop") t.monitors = { ...p, mode: "", modes: p.modes.filter((x) => x.name !== v) };
        else if (m) (m[what] = v.to), (live.last = `${what} on ${m.name}: ${v.to}`), (t.monitors = { ...p, mode: "" });
        save();
      }
      return null;
    }
    case "panel_state": {
      const on = IDS.filter(isOn);
      const when = (id, v) => (isOn(id) ? v : null);
      const p = prefs("sound");
      return { on, more: IDS.length - on.length, focus: focus(), minutes: prefs("focus").minutes, monitors: when("monitors", { monitors: live.monitors, modes: prefs("monitors").modes.map((m) => m.name), together: false, last: live.last }), sound: when("sound", { main: live.main, outs: ["desk", "phones"], rules: state.sound().rules, names: p.outs.map((o) => [o.id, o.name]) }), awake: when("awake", { choice: s.awakeNow ?? "off", word: word("awake")[0] }), batteries: when("batteries", batteries().filter((d) => !prefs("batteries").hidden.includes(d.id))), icons: when("icons", live.showing), tests: [], colours: ["#33ff99", "#ff7ad9", "#ffb340"], picked: live.picked };
    }
    case "panel_suggest": {
      const all = [["focus 25", "a round, then a break", "focus"], ["timer 5", "minutes, and a name if you like: timer 4 tea", ""], ["sound headphones", "play here from now on", "sound"], ["test pixels", "dead pixels", "tests"], ["find", "find the cursor", "find"], ["stop", "the focus round and the timer", ""]];
      const q = a.typed.trim().toLowerCase();
      return q ? all.filter((x) => x[0].startsWith(q) || q.startsWith(x[0].split(" ")[0])).map(([l, says, id]) => [q.length > l.length ? q : l, id && !isOn(id) ? `${names[id] ?? id}: that tool is off` : says]) : [];
    }
    case "panel_run": {
      const [w, n, ...rest] = a.line.split(" ");
      if (w === "focus" && n !== "stop") return start(Number(n) || 25), `focus: ${n || 25} min`;
      if (w === "timer" && n !== "stop") return (live.timer = { name: rest.join(" "), end: Date.now() + Number(n) * 60000 }), `timer: ${n} min`;
      if (n === "stop" || w === "stop") return n !== "timer" && w !== "timer" && (live.round = null), w !== "focus" && n !== "focus" && (live.timer = null), "stopped";
      if (w === "dim") return live.monitors.forEach((m) => (m.level = Number(n))), `monitors at ${n}%`;
      if (w === "icons") return (live.showing = !live.showing), live.showing ? "icons showing" : "icons hidden";
      if (w === "awake") return (s.awakeNow = n === "off" ? "off" : n ? "60" : "on"), save(), "awake";
      if (w === "sound") return (live.main = prefs("sound").outs.find((o) => o.name.startsWith(n)).id), `playing on ${n}`;
      if (w === "use") return (live.picked = null), "done";
      return "";
    }
    case "panel_take":
      live.picked = a.colour;
      return null;
    case "panel_fit":
    case "panel_close":
      return null;
    case "panel_page":
      location.href = `/#${a.page}`;
      return null;
  }
  return undefined;
}
