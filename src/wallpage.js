// Settings → wallpaper → one wallpaper's own page (owner picked layout A of
// docs/ideas/wallpaper-preview-page-mockup.html, 2026-12-03: friends found the
// previews too small). A click on a card opens it in place of the grid:
//   < all wallpapers (Esc)            < prev  n / N  next > (← →, the tab's cards)
//   a big live preview, 16:9, hover works (the cursor is passed in), full window
//   name, tag, about, use it / save a still, then "set it up" and "how it reacts"
// The URL says which: #wallpaper/jellyfish (reload or reopen comes back here).
// Only one big wallpaper runs at a time (the preview or the full window), and
// neither runs once you leave the page: a wallpaper costs real memory.
//
// main.js still builds each wallpaper's details (.wall-detail: its options and
// buttons, wired to the cards) once; they live in this page's `details` box and
// only the open one shows.

const $ = (sel, root = document) => root.querySelector(sel);

// try it on the preview (only the preview hears these, never the desktop)
const TRY_APPS = [
  ["whatsapp", [37, 211, 102]],
  ["gmail", [234, 67, 53]],
  ["slack", [224, 30, 90]],
  ["discord", [88, 101, 242]],
  ["spotify", [29, 185, 84]],
];

import { loadFrame } from "./frames.js";

/**
 * cards: main.js's Map id -> { el, detail, ... }; src(id, full): the big page's URL;
 * choose(id): use it; name(id): its name
 */
export function startWallPage({ cards, src, choose, name }) {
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
      <iframe title="preview" tabindex="-1" src="about:blank"></iframe>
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
    <div class="wp-screen"><iframe title="wallpaper" tabindex="-1" src="about:blank"></iframe></div>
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
  const bigFrame = $("iframe", big);
  const fullFrame = $("iframe", full);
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
    location.replace(`#wallpaper/${id}`); // stepping doesn't pile up history
  }

  // ---- the frames: one live at a time ----
  const setSrc = loadFrame; // no history entries: the mouse back button goes back a page
  function load() {
    if (!openId) return;
    setSrc(bigFrame, fullOn ? "about:blank" : src(openId, false));
    setSrc(fullFrame, fullOn ? src(openId, true) : "about:blank");
  }
  function unload() {
    setSrc(bigFrame, "about:blank");
    setSrc(fullFrame, "about:blank");
  }

  // ---- hover: frames get no pointer events of their own (they're framed),
  // so the cursor is passed in like the app does on the desktop ----
  function passCursor(box, frame) {
    const post = (at) => frame.contentWindow?.postMessage({ type: "cursor", at }, location.origin);
    box.addEventListener("pointermove", (e) => {
      if (e.target.closest(".wp-bar, button")) return post(null);
      const r = frame.getBoundingClientRect(), k = r.width / (frame.offsetWidth || r.width); // the frame may be scaled (--k)
      post({ x: (e.clientX - r.left) / k, y: (e.clientY - r.top) / k });
    });
    box.addEventListener("pointerleave", () => post(null));
  }
  passCursor(big, bigFrame);
  // the big preview draws at most 1280 x 720 and is scaled up past that (wallpage.css)
  new ResizeObserver(([e]) => big.style.setProperty("--k", String(Math.max(1, e.contentRect.width / 1280)))).observe(big);
  passCursor(full, fullFrame);

  // A wallpaper only runs while this window is showing (not while minimised)
  const tellPaused = () => {
    for (const f of [bigFrame, fullFrame]) f.contentWindow?.postMessage({ type: "paused", value: document.hidden }, location.origin);
  };
  document.addEventListener("visibilitychange", tellPaused);

  // ---- try it: reactions sent to the preview only ----
  const tried = { lanterns: [], count: 0, n: 0 };
  const frameNow = () => (fullOn ? fullFrame : bigFrame);
  const react = (reaction) => frameNow().contentWindow?.postMessage({ type: "reaction", reaction }, location.origin);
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
  // a fresh page (options changed, full window) gets what was being tried
  for (const f of [bigFrame, fullFrame])
    f.addEventListener("load", () => {
      tellPaused();
      if (f !== frameNow()) return;
      if (tried.lanterns.length) react({ type: "lanterns", items: tried.lanterns });
      if (tried.count) react({ type: "count", n: tried.count });
    });
  // a waiting app marked seen on the preview
  addEventListener("message", (e) => {
    if (e.origin !== location.origin || e.data?.type !== "seen" || e.source !== frameNow().contentWindow) return;
    tried.lanterns = tried.lanterns.filter((l) => l.source !== e.data.source);
    react({ type: "lanterns", items: tried.lanterns });
    tryNote();
  });

  // ---- full window ----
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
    if (id && !cards.has(id)) return location.replace("#wallpaper");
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

  $(".wp-back", root).addEventListener("click", () => (location.hash = "#wallpaper"));
  $(".wp-prev", root).addEventListener("click", () => step(-1));
  $(".wp-next", root).addEventListener("click", () => step(1));
  $(".wp-fs", root).addEventListener("click", () => showFull(true));
  $(".wp-fprev", full).addEventListener("click", () => step(-1));
  $(".wp-fnext", full).addEventListener("click", () => step(1));
  $(".wp-fclose", full).addEventListener("click", () => showFull(false));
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
      if (fullOn) showFull(false);
      else location.hash = "#wallpaper";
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
