// Wallpaper pictures drawn by the app itself (previews.rs; WS5-3, WS5-5), for
// the wallpaper cards (main.js) and the first-run step (welcomepage.js).
// DEC-3 (owner, 2026-12-06): stills, and the one under the cursor animates,
// its frames copied into the page. One live at a time.
//
// They're laid out as on a 960 px wide screen (the previews' page size) and
// drawn at the size asked for. A wallpaper the app can't draw here is an
// error from still() and false from live(): the caller keeps what it has.

const PAGE_W = 960;

/** invoke: main.js's; inApp: running in the app (not a plain browser) */
export function livePics({ invoke, inApp }) {
  let current = null; // the live one: { stop }

  /** Wallpaper `id` with its options (`query`) at w x h px, scene time `at`: a PNG blob */
  async function still(id, query, w, h, at = 40) {
    if (!inApp) throw new Error("not in the app");
    const bytes = await invoke("card_still", { id, query, w, h, dpr: w / PAGE_W, at });
    return new Blob([bytes], { type: "image/png" });
  }

  /** Draw wallpaper `id` live on `canvas` (at its width x height), 20 frames a
   * second at most, until stop() or another live(). shown() after the first
   * frame. False when it can't be drawn; else { hue }, the
   * wallpaper's own hue if it picks one (the big jellyfish), or null. */
  async function live(canvas, id, query, shown = () => {}) {
    // the last one's loop ends; card_live replaces it in the app (a
    // card_live_stop first could arrive after it and end the new one)
    current = null;
    const me = { canvas };
    current = me;
    const { width: w, height: h } = canvas;
    let hue = null;
    try {
      hue = await invoke("card_live", { id, query, w, h, dpr: w / PAGE_W });
    } catch {
      if (current === me) current = null;
      return false;
    }
    // stopped while it was being made (a newer live() replaces it on its own)
    if (current === null) invoke("card_live_stop");
    if (current !== me) return { hue };
    const ctx = canvas.getContext("2d");
    (async () => {
      let first = true;
      while (current === me) {
        const t0 = performance.now();
        let bytes;
        try {
          bytes = await invoke("card_frame");
        } catch {
          break;
        }
        if (current !== me) break;
        ctx.putImageData(new ImageData(new Uint8ClampedArray(bytes), w, h), 0, 0);
        if (first) shown();
        first = false;
        await new Promise((r) => setTimeout(r, Math.max(0, 50 - (performance.now() - t0))));
      }
    })();
    return { hue };
  }

  function stop() {
    if (!current) return;
    current = null;
    invoke("card_live_stop");
  }

  if (inApp) addEventListener("pagehide", stop);
  /** is `canvas` the one being drawn live now? */
  const drawing = (canvas) => current?.canvas === canvas;
  return { still, live, stop, drawing };
}
