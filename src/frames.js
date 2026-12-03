// Loading a page into an iframe without touching the back history.
//
// Setting an iframe's src after it has loaded something adds an entry to the
// window's history, so the mouse's back button (and Alt+Left) stepped the
// previews back through old wallpapers and about:blank instead of going back a
// page (owner, 2026-12-03: "clicking back on my mouse is breaking things").
// location.replace() inside the frame swaps its page without an entry; every
// page we load is same-origin, so we can reach it. A frame that isn't in the
// document yet has no window: plain src then (that adds no entry either).

/** The URL a frame was last asked to show (its src attribute goes stale). */
export const frameUrl = (frame) => frame.dataset.url ?? frame.getAttribute("src") ?? "";

// Going back still restores each frame to the page it had at that point in
// history, after our hashchange handler has asked for another one (seen: a
// wallpaper's big preview came back after "back" had unloaded it). So a frame
// checks on every load that it shows what it was last asked for, and puts
// that back if not.
const watched = new WeakSet();
function watch(frame) {
  if (watched.has(frame)) return;
  watched.add(frame);
  frame.addEventListener("load", () => {
    const want = frame.dataset.url;
    const win = frame.contentWindow;
    if (!want || !win) return;
    const wantHref = new URL(want, location.href).href;
    try {
      if (win.location.href !== wantHref) win.location.replace(wantHref);
    } catch {
      // not reachable: leave it
    }
  });
}

/** Show `url` in `frame`, without a history entry. */
export function loadFrame(frame, url) {
  watch(frame);
  if (frameUrl(frame) === url) return;
  frame.dataset.url = url;
  const win = frame.isConnected ? frame.contentWindow : null;
  try {
    if (win) return win.location.replace(new URL(url, location.href).href);
  } catch {
    // not reachable (shouldn't happen: same origin): fall back to src
  }
  frame.src = url;
}
