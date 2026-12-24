// Settings → wallpaper → one wallpaper's own page (owner picked layout A of
// docs/ideas/wallpaper-preview-page-mockup.html, 2026-12-03: friends found the
// previews too small). A click on a card opens it in place of the grid:
//   < all wallpapers (Esc)            < prev  n / N  next > (← →, the tab's cards)
//   a big live preview, 16:9, hover works (the cursor is passed in), full window
//   name, tag, about, use it / save a still, then "set it up" and "how it reacts"
// The URL says which: #wallpaper/jellyfish (reload or reopen comes back here).
// Only one big wallpaper runs at a time (the preview or the full window), and
// neither runs once you leave the page: a wallpaper costs real memory.
// The app draws it (previews.rs wall_live, on the walls' graphics device or
// the CPU) and its frames are copied onto a canvas here, with the cursor and
// "try it"'s reactions passed in as the walls get them.
//
// main.js still builds each wallpaper's details (.wall-detail: its options and
// buttons, wired to the cards) once; they live in this page's `details` box and
// only the open one shows.

import * as nav from "./nav.js";

const $ = (sel, root = document) => root.querySelector(sel);

// try it on the preview (only the preview hears these, never the desktop)
const TRY_APPS = [
  ["whatsapp", [37, 211, 102]],
  ["gmail", [234, 67, 53]],
  ["slack", [224, 30, 90]],
  ["discord", [88, 101, 242]],
  ["spotify", [29, 185, 84]],
];

/**
 * cards: main.js's Map id -> { el, detail, ... }; invoke: main.js's;
 * query(id): the wallpaper's options as the walls take them (render= included);
 * fps(full): frames a second for the preview or the full window;
 * choose(id): use it; name(id): its name
 */
export function startWallPage({ cards, invoke, query, fps, choose, name }) {
  const pageEl = $("#page-wallpaper");
  const root = document.createElement("div");
  root.className = "wall-page";
  root.hidden = true;
  root.tabIndex = -1;
  root.innerHTML = `
    <div class="wp-crumbs">
      <button type="button" class="wp-link wp-back">&lt; all wallpapers</button>
      <div class="wp-step">
        <button type="button" class="wp-link wp-prev" aria-label="previous wallpaper">&lt; prev</button>
        <span class="dim wp-pos"></span>
        <button type="button" class="wp-link wp-next" aria-label="next wallpaper">next &gt;</button>
      </div>
    </div>
    <div class="wp-big">
      <canvas class="wp-pic"></canvas>
      <span class="wp-why dim" role="status" hidden></span>
      <span class="wp-hint" aria-hidden="true">move the cursor over it: hover works here</span>
      <button type="button" class="wp-link wp-fs">full window</button>
    </div>
    <div class="wp-details"></div>`;
  pageEl.append(root);

  const full = document.createElement("div");
  full.className = "wp-full";
  full.hidden = true;
  full.setAttribute("role", "dialog");
  full.setAttribute("aria-label", "wallpaper, full window");
  full.innerHTML = `
    <div class="wp-screen"><canvas class="wp-pic"></canvas><span class="wp-why dim" role="status" hidden></span></div>
    <div class="wp-bar">
      <button type="button" class="wp-link wp-fprev" aria-label="previous wallpaper">&lt;</button>
      <span class="wp-fname"></span>
      <button type="button" class="wp-link wp-fnext" aria-label="next wallpaper">&gt;</button>
      <span class="dim">·</span>
      <button type="button" class="wp-fuse">use it</button>
      <span class="dim">·</span>
      <button type="button" class="wp-link wp-fclose">close · Esc</button>
    </div>`;
  document.body.append(full);

  const big = $(".wp-big", root);
  const bigPic = $("canvas", big);
  const fullPic = $("canvas", full);
  let openId = null;
  let fullOn = false;

  // ---- which wallpapers prev/next step through: the tab's visible cards ----
  function order() {
    const shown = [...$("#cards").children].filter((el) => el.dataset.id && !el.hidden).map((el) => el.dataset.id);
    return shown.includes(openId) ? shown : [...cards.keys()];
  }
  function step(by) {
    const list = order();
    const i = list.indexOf(openId);
    const id = list[(i + by + list.length) % list.length];
    nav.replace(`#wallpaper/${id}`); // stepping doesn't pile up history
  }

  // ---- the picture: one live at a time, the preview's or the full window's ----
  // It's laid out as a screen the canvas's size in CSS px (hover and the
  // characters at their desktop size), drawn at the screen's pixels, 1920
  // wide at most.
  let live = null; // { canvas, w, h, css: [w, h], cursor }
  const picNow = () => (fullOn ? fullPic : bigPic);
  const why = (canvas, text) => {
    const el = canvas.nextElementSibling;
    el.textContent = text;
    el.hidden = !text;
  };
  async function load() {
    if (!openId) return stop();
    const canvas = picNow();
    const r = canvas.getBoundingClientRect();
    if (!r.width || !r.height) return stop();
    // The last picture's loop ends here; wall_live replaces it in the app.
    // No card_live_stop first: a sync command, it can reach the preview
    // thread after the async wall_live and end the new picture (seen
    // 2026-12-07: a black page, every frame "isn't live").
    live = null;
    const w = Math.max(16, Math.min(1920, Math.round(r.width * devicePixelRatio)));
    const h = Math.max(9, Math.min(1200, Math.round((w * r.height) / r.width)));
    const me = { canvas, w, h, css: [r.width, r.height], cursor: null };
    live = me;
    why(canvas, "");
    try {
      await invoke("wall_live", { id: openId, query: query(openId), w, h, dpr: w / r.width });
    } catch (e) {
      if (live === me) {
        live = null;
        why(canvas, `can't draw it here: ${e}`);
      }
      return;
    }
    if (live !== me) return; // another took its place meanwhile (and stopped it)
    canvas.width = w;
    canvas.height = h;
    // a fresh picture (options changed, full window) gets what was being tried
    if (tried.lanterns.length) react({ type: "lanterns", items: tried.lanterns });
    if (tried.count) react({ type: "count", n: tried.count });
    const ctx = canvas.getContext("2d");
    const every = 1000 / Math.max(1, fps(fullOn));
    while (live === me) {
      const t0 = performance.now();
      // only while this window is showing (not while minimised)
      if (!document.hidden) {
        let bytes;
        try {
          bytes = new Uint8Array(await invoke("wall_frame", { cursor: me.cursor }));
        } catch {
          break;
        }
        if (live !== me) break;
        ctx.putImageData(new ImageData(new Uint8ClampedArray(bytes.buffer, 0, w * h * 4), w, h), 0, 0);
        // a waiting app the cursor rested on: its name comes after the pixels
        if (bytes.length > w * h * 4) seen(new TextDecoder().decode(bytes.subarray(w * h * 4)));
      }
      await new Promise((r) => setTimeout(r, Math.max(0, (document.hidden ? 250 : every) - (performance.now() - t0))));
    }
  }
  function stop() {
    if (!live) return;
    live = null;
    invoke("card_live_stop");
  }
  const unload = stop;

  // ---- hover: the cursor is passed in like the app does on the desktop ----
  function passCursor(box) {
    const set = (at) => live && (live.cursor = at);
    box.addEventListener("pointermove", (e) => {
      if (!live || e.target.closest(".wp-bar, button")) return set(null);
      const r = live.canvas.getBoundingClientRect();
      if (!r.width) return set(null);
      const x = ((e.clientX - r.left) * live.css[0]) / r.width, y = ((e.clientY - r.top) * live.css[1]) / r.height;
      set(x >= 0 && y >= 0 && x < live.css[0] && y < live.css[1] ? [x, y] : null);
    });
    box.addEventListener("pointerleave", () => set(null));
  }
  passCursor(big);
  passCursor(full);
  // a new size (the window resized): drawn again at it
  let sized = 0;
  new ResizeObserver(() => {
    clearTimeout(sized);
    sized = setTimeout(() => {
      if (!live) return;
      // the first call comes as it's observed: the same size, nothing to do
      const r = live.canvas.getBoundingClientRect();
      if (Math.abs(r.width - live.css[0]) > 1 || Math.abs(r.height - live.css[1]) > 1) load();
    }, 300);
  }).observe(big);
  addEventListener("pagehide", stop);

  // ---- try it: reactions sent to the preview only ----
  const tried = { lanterns: [], count: 0, n: 0 };
  const react = (reaction) => live && invoke("wall_react", { reaction });
  function tryNote() {
    const note = $(".wd-try-note", cards.get(openId)?.detail ?? root);
    if (!note) return;
    const k = tried.lanterns.length;
    note.textContent = k ? `${k} waiting on the preview: rest the cursor on one to mark it seen` : tried.count ? `${tried.count} unread on the preview` : "";
  }
  function tryIt(what) {
    if (what === "message") {
      const [source, colour] = TRY_APPS[tried.n++ % TRY_APPS.length];
      react({ type: "pulse", colour, afterglow: 4, source });
    } else if (what === "waiting") {
      const next = TRY_APPS.find(([s]) => !tried.lanterns.some((l) => l.source === s));
      tried.lanterns = next ? [...tried.lanterns, { source: next[0], colour: next[1] }] : [];
      react({ type: "lanterns", items: tried.lanterns });
      if (next) react({ type: "pulse", colour: next[1], afterglow: 4, source: next[0] });
    } else if (what === "count") {
      tried.count = tried.count >= 12 ? 0 : tried.count + 3;
      react({ type: "count", n: tried.count });
    } else if (what === "flash") react({ type: "flash" });
    tryNote();
  }
  function resetTried() {
    Object.assign(tried, { lanterns: [], count: 0 });
    tryNote();
  }
  // a waiting app marked seen on the preview
  function seen(source) {
    tried.lanterns = tried.lanterns.filter((l) => l.source !== source);
    react({ type: "lanterns", items: tried.lanterns });
    tryNote();
  }

  // ---- full window (a view over the page: back closes it, nav.js) ----
  nav.view("full", (on) => !!on !== fullOn && openId && showFull(!!on));
  function showFull(on) {
    fullOn = on;
    full.hidden = !on;
    document.body.classList.toggle("wp-full-open", on);
    paint();
    load();
    if (on) $(".wp-fclose", full).focus();
    else $(".wp-fs", root).focus();
  }

  function paint() {
    const list = order();
    $(".wp-pos", root).textContent = `${list.indexOf(openId) + 1} / ${list.length}`;
    $(".wp-fname", full).textContent = name(openId);
    const fuse = $(".wp-fuse", full);
    const showing = cards.get(openId)?.detail.querySelector(".use")?.disabled;
    fuse.textContent = showing ? "showing now" : "use it";
    fuse.disabled = !!showing;
    big.setAttribute("aria-label", `${name(openId)}, live preview`);
  }

  // ---- open / close (from the URL: main.js show() calls route) ----
  function route(id) {
    if (id && !cards.has(id)) return nav.replace("#wallpaper");
    const was = openId;
    if (!id) {
      openId = null;
      root.hidden = true;
      pageEl.classList.remove("wp-open");
      if (fullOn) showFull(false);
      unload();
      resetTried();
      for (const c of cards.values()) c.detail.hidden = true;
      // back on the grid: the card you came from
      if (was) cards.get(was)?.el.focus({ preventScroll: false });
      return;
    }
    openId = id;
    for (const [cid, c] of cards) c.detail.hidden = cid !== id;
    root.hidden = false;
    pageEl.classList.add("wp-open");
    if (was !== id) resetTried();
    paint();
    load();
    if (!was) root.focus({ preventScroll: true }); // Tab goes on from here; no ring on a button nobody chose
  }

  $(".wp-back", root).addEventListener("click", () => nav.up("#wallpaper"));
  $(".wp-prev", root).addEventListener("click", () => step(-1));
  $(".wp-next", root).addEventListener("click", () => step(1));
  $(".wp-fs", root).addEventListener("click", () => nav.open("full"));
  $(".wp-fprev", full).addEventListener("click", () => step(-1));
  $(".wp-fnext", full).addEventListener("click", () => step(1));
  $(".wp-fclose", full).addEventListener("click", () => nav.close("full"));
  $(".wp-fuse", full).addEventListener("click", async () => {
    await choose(openId);
    paint();
  });
  root.addEventListener("click", (e) => {
    const b = e.target.closest("[data-try]");
    if (b) tryIt(b.dataset.try);
  });

  addEventListener("keydown", (e) => {
    if (!openId || e.altKey || e.ctrlKey || e.metaKey || e.defaultPrevented) return;
    if (e.target.closest?.("select, input, textarea, [contenteditable]")) return;
    if (e.key === "Escape") {
      e.preventDefault();
      if (fullOn) nav.close("full");
      else nav.up("#wallpaper");
    } else if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
      e.preventDefault();
      step(e.key === "ArrowLeft" ? -1 : 1);
    }
  });

  return {
    details: $(".wp-details", root),
    route,
    /** the open wallpaper's options or the one showing changed: new pages, new button */
    refresh(id) {
      if (!openId || (id && id !== openId)) return;
      paint();
      load();
    },
    open: () => openId,
  };
}
