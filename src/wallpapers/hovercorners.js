// Hover corners (host.js; hover.rs): rest the cursor in a corner of a
// monitor and its action runs. A label fades in there, "[ quiet ]", and
// lights up letter by letter while you stay; when it's full the action runs
// and the label says what happened ("quiet for 1 h"), then fades. Leave the
// corner before it's full and nothing happens. It runs once per visit:
// leave and come back to do it again.
//
// "list" is different: it runs nothing. Resting there shows everything
// waiting (the app's colour, its name, how many, how long ago), kept up to
// date while you stay, gone when you leave.
//
// Corners only work while the desktop is showing on that monitor (a corner
// behind app windows never fires; "pause" also works while paused by you, so
// it can unpause), and never in the clock's or the now-playing card's corner
// (taken()). Nothing runs while no corner is set.
//
// prefs: { corners: { "top-left": "quiet", ... } } (hover.rs Hover)
// state(): what hover_state says; act(action): runs it, resolves to the line
// to show.

const ZONE_W = 110; // CSS px from the side
const ZONE_TOP = 90; // from the top
const ZONE_BOTTOM = 140; // from the bottom (the taskbar or Dock too)
const EDGE_X = 36;
const EDGE_TOP = 30;
const EDGE_BOTTOM = 72; // clear of a taskbar
const WAIT = 300; // ms in the corner before the label shows
const FILL = 1200; // ms for it to fill
const SAID = 1600; // ms the result stays
const LIST_EVERY = 2000; // ms between looks while the list is up
const LIST_MAX = 8; // lines unless the settings say (list_lines); the rest as "and 3 more"
const JOB_WORDS = { needs: "needs you", done: "done", failed: "failed" };

const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;

/** What a corner's label says, for the state now; null: nothing to do */
export function labelFor(action, st) {
  switch (action) {
    case "quiet":
      return st.quiet ? "end quiet" : "quiet";
    case "seen":
      return st.waiting ? "all seen" : null;
    case "pause":
      return st.paused ? "play wallpaper" : "pause wallpaper";
    case "next":
      return "next wallpaper";
    case "awake":
      return st.awake ? "stop keeping awake" : "keep awake";
    default:
      return null;
  }
}

function css() {
  const style = document.createElement("style");
  style.textContent = `
    .hover-corner {
      position: absolute; pointer-events: none; z-index: 3; margin: 0;
      font: 400 13px/1.2 "JetBrains Mono", ui-monospace, Consolas, monospace;
      font-variant-ligatures: none; white-space: pre;
      color: rgba(var(--glow), .28);
      opacity: 0; transition: opacity .35s ease;
    }
    .hover-corner.on { opacity: 1; }
    .hover-corner.list { line-height: 1.5; }
    .hover-corner b { font-weight: 400; color: var(--fg); text-shadow: 0 0 6px rgba(var(--glow), var(--glow-a)); }
    .hover-corner b.head { color: var(--bright); }
    @media (prefers-reduced-motion: reduce) { .hover-corner { transition: none; } }`;
  document.head.append(style);
}

const ago = (ms) => {
  if (!ms) return "";
  const m = Math.round((Date.now() - ms) / 60000);
  return m < 1 ? "now" : m < 60 ? `${m} min` : m < 1440 ? `${Math.round(m / 60)} h` : `${Math.round(m / 1440)} d`;
};

/** The "list" corner's text: one line per thing waiting, padded into
 * columns. opts: { lines, jobs } (hover.rs list_lines, list_jobs) */
export function listHTML(all, { lines = LIST_MAX, jobs = true } = {}) {
  const list = jobs ? all ?? [] : (all ?? []).filter((w) => !w.kind);
  if (!list?.length) return `<b>[ nothing waiting ]</b>`;
  const rows = list.slice(0, lines).map((w) => ({
    colour: /^#[0-9a-f]{6}$/i.test(w.colour) ? w.colour : "",
    name: String(w.name ?? "").slice(0, 22),
    what: JOB_WORDS[w.kind] ?? (w.count ? String(w.count) : "new"),
    when: ago(w.at),
  }));
  const nameW = Math.max(...rows.map((r) => r.name.length));
  const whatW = Math.max(...rows.map((r) => r.what.length));
  const out = rows.map((r) => {
    const dot = `<span style="color:${r.colour || "var(--fg)"};text-shadow:0 0 6px ${r.colour || "var(--fg)"}">•</span>`;
    return `${dot} <b>${esc(r.name.padEnd(nameW))}</b>  ${esc(r.what.padStart(whatW))}${r.when ? "  " + esc(r.when.padStart(6)) : ""}`;
  });
  if (list.length > lines) out.push(esc(`  and ${list.length - lines} more`));
  const head = `<b>waiting</b> ${list.length}`;
  return [head, ...out].join("\n");
}

const esc = (s) => s.replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[c]);

/**
 * frames: [{ x, y, w, h, paused }] in CSS px (host.js).
 * Returns { cursor(p | null), configure(prefs) }.
 */
export function hoverCorners(frames, prefs = {}, { state, act, taken = () => [], root = document.body }) {
  css();
  let cfg = { corners: {}, ...prefs };

  const spots = frames.map((fr) => {
    const el = document.createElement("pre");
    el.className = "hover-corner";
    el.setAttribute("aria-hidden", "true");
    root.append(el);
    return { fr, el, listTimer: 0, corner: null, since: 0, p: 0, label: null, action: null, done: false, raf: 0, last: 0, ask: 0, hideTimer: 0 };
  });

  /** The corner of this frame the cursor is in, if it has an action */
  function cornerAt(fr, p) {
    if (!p) return null;
    const left = p.x >= fr.x && p.x < fr.x + ZONE_W;
    const right = p.x >= fr.x + fr.w - ZONE_W && p.x < fr.x + fr.w;
    const top = p.y >= fr.y && p.y < fr.y + ZONE_TOP;
    const bottom = p.y >= fr.y + fr.h - ZONE_BOTTOM && p.y < fr.y + fr.h;
    const corner = (top ? "top" : bottom ? "bottom" : "") + "-" + (left ? "left" : right ? "right" : "");
    if (!cfg.corners?.[corner] || taken().includes(corner)) return null;
    return corner;
  }

  function place(s) {
    const { x, y, w, h } = s.fr;
    const right = s.corner.endsWith("right");
    const bottom = s.corner.startsWith("bottom");
    Object.assign(s.el.style, {
      left: right ? "" : `${x + EDGE_X}px`,
      right: right ? `${innerWidth - (x + w) + EDGE_X}px` : "",
      top: bottom ? "" : `${y + EDGE_TOP}px`,
      bottom: bottom ? `${innerHeight - (y + h) + EDGE_BOTTOM}px` : "",
    });
  }

  // "[ quiet ]" with the first p of it lit, the leading letter brightest
  function draw(s) {
    const text = `[ ${s.label} ]`;
    const n = s.done ? text.length : Math.round(s.p * text.length);
    const lit = text.slice(0, n);
    const head = !s.done && n > 0 && n < text.length;
    s.el.innerHTML = head ? `<b>${esc(lit.slice(0, -1))}</b><b class="head">${esc(lit.slice(-1))}</b>${esc(text.slice(n))}` : `<b>${esc(lit)}</b>${esc(text.slice(n))}`;
  }

  function hide(s) {
    s.el.classList.remove("on");
    cancelAnimationFrame(s.raf);
    s.raf = 0;
  }

  function loop(s, now) {
    const dt = now - s.last;
    s.last = now;
    if (s.done) return void (s.raf = 0);
    if (now - s.since > WAIT && s.label) {
      s.el.classList.add("on");
      s.p = reduced ? 1 : Math.min(1, s.p + dt / FILL);
      draw(s);
    }
    if (s.p >= 1) {
      s.done = true; // once per visit
      const action = s.action;
      Promise.resolve(act(action))
        .then((said) => {
          if (s.action !== action || !s.done) return;
          s.label = typeof said === "string" && said ? said : s.label;
          draw(s);
          s.el.classList.add("on");
          clearTimeout(s.hideTimer);
          s.hideTimer = setTimeout(() => s.el.classList.remove("on"), SAID);
        })
        .catch(() => s.el.classList.remove("on"));
      s.raf = 0;
      return;
    }
    s.raf = requestAnimationFrame((t) => loop(s, t));
  }

  function enter(s, corner) {
    s.corner = corner;
    s.action = cfg.corners[corner];
    s.since = performance.now();
    s.p = 0;
    s.done = false;
    s.label = null;
    clearTimeout(s.hideTimer);
    place(s);
    // ask what the action would do now, and whether it may run here
    const ask = ++s.ask;
    Promise.resolve(state())
      .then((st) => {
        if (ask !== s.ask || !st) return;
        // behind app windows: only "pause" while you paused it
        if (s.fr.paused && !(s.action === "pause" && st.paused)) return;
        if (s.action === "list") {
          s.listTimer = setTimeout(() => ask === s.ask && showList(s, st), Math.max(0, WAIT - (performance.now() - s.since)));
          return;
        }
        s.el.classList.remove("list");
        s.label = labelFor(s.action, st);
        if (!s.label) return;
        s.last = performance.now();
        if (!s.raf) s.raf = requestAnimationFrame((t) => loop(s, t));
      })
      .catch(() => {});
  }

  // the "list" corner: shown while you stay, looked at again every so often
  function showList(s, st) {
    s.el.classList.add("list");
    s.el.innerHTML = listHTML(st.list, { lines: cfg.list_lines, jobs: cfg.list_jobs });
    clearTimeout(s.hideTimer);
    s.el.classList.add("on");
    clearTimeout(s.listTimer);
    const ask = s.ask;
    s.listTimer = setTimeout(() => {
      if (ask !== s.ask) return;
      Promise.resolve(state())
        .then((next) => ask === s.ask && next && showList(s, next))
        .catch(() => {});
    }, LIST_EVERY);
  }

  function leave(s) {
    clearTimeout(s.listTimer);
    if (s.action === "list") {
      s.el.classList.remove("on");
      setTimeout(() => !s.corner && s.el.classList.remove("list"), 400);
    }
    s.ask++;
    s.corner = null;
    s.action = null;
    if (!s.done) hide(s); // a result stays its moment
    else s.raf = 0;
  }

  return {
    cursor(p) {
      for (const s of spots) {
        const corner = Object.keys(cfg.corners ?? {}).length ? cornerAt(s.fr, p) : null;
        if (corner === s.corner) continue;
        if (s.corner) leave(s);
        if (corner) enter(s, corner);
      }
    },
    configure(next) {
      cfg = { corners: {}, ...cfg, ...next };
      spots.forEach((s) => s.corner && leave(s));
    },
  };
}
