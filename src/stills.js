// The wallpaper cards' pictures (Settings → wallpaper). A grid of live
// wallpapers made scrolling crawl even while they were paused (each is a whole
// page with its own graphics context, in this window), so a card shows a
// still, and only the card under the cursor runs live (owner, 2026-12-03).
//
// A still is made once per wallpaper, options and renderer, by the app
// (previews.rs card_still, on the walls' graphics device); one at
// a time, and only for cards on screen (WS5-3): the rest wait until they're
// scrolled to (resume). They are kept in IndexedDB between openings of the
// Settings window (which is made new each time), one per wallpaper; a new
// build makes them again (__BUILD_ID__, vite.config.js), since wallpapers change.

const DB = "afterglow-stills", STORE = "stills";
const W = 960, H = 540; // the card previews' page size (style.css .preview)
const WAIT = 20000; // the longest a still may take before the next card's turn

let db = null;
function open() {
  if (db) return db;
  db = new Promise((resolve) => {
    try {
      const req = indexedDB.open(DB, 1);
      req.onupgradeneeded = () => req.result.createObjectStore(STORE);
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => resolve(null);
    } catch {
      resolve(null);
    }
  });
  return db;
}
async function get(id) {
  const d = await open();
  if (!d) return null;
  return new Promise((resolve) => {
    const req = d.transaction(STORE).objectStore(STORE).get(id);
    req.onsuccess = () => resolve(req.result ?? null);
    req.onerror = () => resolve(null);
  });
}
async function put(id, value) {
  const d = await open();
  if (!d) return;
  d.transaction(STORE, "readwrite").objectStore(STORE).put(value, id);
}

/**
 * cards: the cards to keep stills for, each { id, img, stillKey, options() };
 * render(id, options, size): resolves { blob } (main.js nativeStill);
 * visible(): whether the card grid is showing.
 */
export function startStills({ render, visible }) {
  const queue = new Set();
  let busy = false;

  function show(card, key, blob) {
    if (card.img.dataset.url) URL.revokeObjectURL(card.img.dataset.url);
    const url = URL.createObjectURL(blob);
    card.img.dataset.url = url;
    card.img.dataset.key = key;
    card.img.src = url;
  }
  const onScreen = (card) => {
    const r = card.img.getBoundingClientRect();
    return r.bottom > 0 && r.top < innerHeight && r.width > 0;
  };

  async function make(card) {
    const key = `${__BUILD_ID__}|${card.stillKey}`;
    if (card.img.dataset.key === key) return;
    const kept = await get(card.id);
    if (kept?.key === key && kept.blob) return show(card, key, kept.blob);
    try {
      // one that never answers mustn't hold up every card after it (seen on a Mac)
      const late = new Promise((_, no) => setTimeout(() => no(new Error(`no answer in ${WAIT / 1000} s`)), WAIT));
      const { blob } = await Promise.race([render(card.id, card.options(), { w: W, h: H, at: 40 }), late]);
      put(card.id, { key, blob });
      if (`${__BUILD_ID__}|${card.stillKey}` === key) show(card, key, blob); // not changed meanwhile
    } catch (e) {
      console.warn(`afterglow: no still for ${card.id}: ${e}`);
    }
  }

  async function run() {
    if (busy) return;
    busy = true;
    try {
      while (queue.size && visible()) {
        const card = [...queue].find(onScreen);
        if (!card) break; // the rest when they're scrolled to
        queue.delete(card);
        await make(card);
      }
    } finally {
      busy = false;
    }
  }

  return {
    /** the card's wallpaper or options changed (or first seen): its still is due */
    want(card) {
      queue.add(card);
      run();
    },
    /** the grid may be showing now, or was scrolled: carry on */
    resume: run,
  };
}
