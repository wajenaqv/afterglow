// Going back and forward in the Settings window: the mouse's back and forward
// buttons, Alt+Left / Alt+Right, and the page's own "< all wallpapers", "done"
// and Esc all walk the same history, so none of them undoes another.
//
// A page is a hash (#apps, #wallpaper/jellyfish). A view is something open
// over a page without a hash of its own: a wallpaper's full window, the
// screensaver's pickers, a step of the first-run setup. Opening either adds one
// entry to the history. Leaving one by its button goes back to the entry
// behind it and never adds another (that was the trouble: after Esc, back
// opened the wallpaper you had just left).
//
// What an entry keeps, in history.state:
//   id     its own name          from   the hash of the entry behind it
//   view, arg                    the view open on it, if any
//   depth, base                  how many views deep, and the page's entry id

const $ = (sel) => document.querySelector(sel);
const views = new Map(); // name -> show(arg), null = closed
const scrolls = new Map(); // entry id -> how far down its page was
let made = 0;
const newId = () => `${Date.now()}-${++made}`;
let here = null; // the entry showing: its state and its hash
let after = ""; // finish(): where to go once back at the page's own entry

// The browser moved (or a link was followed): note which entry shows now.
function arrive() {
  const s = history.state;
  if (here && s?.id === here.id) return void (here.hash = location.hash);
  if (here) scrolls.set(here.id, $("main").scrollTop);
  if (!s?.id) history.replaceState({ id: newId(), from: here?.hash ?? "", depth: 0 }, "", location.hash || "#wallpaper");
  // stepped to another wallpaper in the full window: the page under it follows
  else if (here?.view && s.id === here.base && location.hash !== here.hash) history.replaceState(s, "", here.hash);
  here = { ...history.state, hash: location.hash };
}

/** Tell every view whether it's open on this entry */
export function sync() {
  for (const [name, show] of views) show(here.view === name ? here.arg : null);
}

/** Put the page back where it was scrolled to when it was left; a new one at its top */
export function restoreScroll() {
  $("main").scrollTop = scrolls.get(here.id) ?? 0;
}

/** Start: show() draws the page the hash names. Before anything else listens for hashchange. */
export function start(show) {
  arrive();
  addEventListener("popstate", () => {
    const was = here.hash;
    arrive();
    if (after) {
      const hash = after;
      after = "";
      return replace(hash);
    }
    // the same page: only its views changed (another page: hashchange comes next)
    if (here.hash === was) {
      sync();
      restoreScroll();
    }
  });
  addEventListener("hashchange", () => {
    arrive();
    show();
    sync();
  });
}

/** A view: show(arg) opens it, show(null) closes it. Called often: only act on a change. */
export function view(name, show) {
  views.set(name, show);
}

/** Open a view over this page */
export function open(name, arg = true) {
  if (here.view === name && here.arg === arg) return;
  scrolls.set(here.id, $("main").scrollTop);
  const state = { id: newId(), from: here.hash, view: name, arg, depth: here.depth + 1, base: here.base ?? here.id };
  history.pushState(state, "", here.hash);
  here = { ...state, hash: here.hash };
  sync();
}

/** Close a view, if it's the one open */
export function close(name) {
  if (here.view === name) history.back();
}

/** Another page in place of this one: nothing added to the history */
export function replace(hash) {
  history.replaceState(history.state, "", hash);
  scrolls.delete(here.id);
  here.hash = hash;
  dispatchEvent(new HashChangeEvent("hashchange"));
}

/** Up to the page this one was opened from: back to it if it's the one behind */
export function up(hash) {
  if (!here.view && here.from === hash) history.back();
  else replace(hash);
}

/** Done with this page and every view on it: go on to another in its place */
export function finish(hash) {
  if (!here.depth) return replace(hash);
  after = hash;
  history.go(-here.depth);
}
