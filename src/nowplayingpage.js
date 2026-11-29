// Settings → corners, now playing's options (nowplaying.rs set_now_playing,
// now_playing_state): when the card shows (hover, always, new songs), its
// size, rest-to-pause, which players count, and on macOS whether Spotify and
// Music are allowed. The song playing now is shown at the top with its cover
// in characters, read again every 2 s while it's in view. Saved as you click.
// Where the card is (and whether it's on at all) is the corners page's
// (cornerspage.js).

import { attempt } from "./powerpage.js";
import { coverFor, coverView } from "./wallpapers/nowplaying.js";

const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];
export const NP_DEFAULTS = { on: false, show: "hover", corner: "bottom-right", size: "medium", rest_to_pause: true, hidden: [] };
const SOURCE_TEXT = { allowed: "allowed", denied: "not allowed", "not-running": "not running", error: "couldn't read it" };

/** changed(prefs): after each change (the corners preview redraws);
 * track(track): the song now, for the preview. Returns { show(saved), get(), set(prefs) }. */
export function startNowPlaying({ invoke, changed = () => {}, track: told = () => {} }) {
  const page = $('.cn-panel[data-for="playing"]');
  const note = $("#np-note");
  const view = coverView($("#np-cover"));
  let cfg = { ...NP_DEFAULTS };
  let changedAt = -Infinity;
  let shownSong = null;
  let state = null;
  // in view: the corners page is open and this corner holds the card
  const inView = () => !page.hidden && !$("#page-corners").hidden && !document.hidden;

  function paint() {
    for (const b of $$("[data-set]", page)) b.setAttribute("aria-pressed", String(String(cfg[b.dataset.set]) === b.dataset.v));
  }

  function change(next) {
    changedAt = performance.now();
    const before = cfg;
    cfg = { ...cfg, ...next };
    paint();
    changed(cfg);
    attempt(invoke("set_now_playing", { prefs: cfg }), () => ((cfg = before), paint(), changed(cfg)), note);
  }

  page.addEventListener("click", (e) => {
    const b = e.target.closest("[data-set]");
    if (!b) return;
    const key = b.dataset.set;
    change({ [key]: key === "rest_to_pause" ? b.dataset.v === "true" : b.dataset.v });
  });
  $("#np-players").addEventListener("change", (e) => {
    const id = e.target.dataset?.player;
    if (!id) return;
    const hidden = new Set(cfg.hidden);
    if (e.target.checked) hidden.delete(id);
    else hidden.add(id);
    change({ hidden: [...hidden] });
  });
  $("#np-source-list").addEventListener("click", (e) => {
    if (e.target.closest("[data-open]")) attempt(invoke("open_link", { url: "x-apple.systempreferences:com.apple.preference.security?Privacy_Automation" }), () => {}, note);
  });

  // ---- what's playing now ----
  async function paintNow(track) {
    const title = $("#np-title");
    const sub = $("#np-sub");
    if (!track) {
      shownSong = null;
      $("#np-now").classList.add("empty");
      title.textContent = "nothing playing right now";
      sub.textContent = "play something and it shows here";
      return;
    }
    $("#np-now").classList.remove("empty");
    title.textContent = track.title;
    sub.textContent = `${track.artist ? `${track.artist} · ` : ""}${track.playing ? "playing" : "paused"} in ${track.player_name}`;
    const key = `${track.song}\u0001${track.cover.length}\u0001${track.playing}`;
    if (key === shownSong) return;
    const first = shownSong === null;
    shownSong = key;
    const cover = await coverFor(track, 24, 12);
    view.show(cover, !first && track.playing);
    if (!track.playing) view.cool(1);
  }

  function paintPlayers(players) {
    const box = $("#np-players");
    $("#np-players-hint").hidden = false;
    const html = players
      .map((p) => `<label><input type="checkbox" data-player="${esc(p.id)}"${p.shown ? " checked" : ""} /> ${esc(p.name)}</label>`)
      .join("");
    if (box.dataset.html !== html) {
      box.innerHTML = html || `<p class="dim">none yet</p>`;
      box.dataset.html = html;
    }
  }

  function paintSources(sources) {
    $("#np-sources").hidden = !sources.length;
    const html = sources
      .map((s) => {
        const open = s.state === "denied" ? ` <button type="button" data-open>open System Settings</button>` : "";
        return `<p><b>${esc(s.name)}</b> <span class="dim">${esc(s.text || SOURCE_TEXT[s.state] || s.state)}</span>${open}</p>`;
      })
      .join("");
    const list = $("#np-source-list");
    if (list.dataset.html !== html) {
      list.innerHTML = html;
      list.dataset.html = html;
    }
  }

  async function refresh() {
    if ($("#page-corners").hidden || document.hidden) return;
    try {
      state = await invoke("now_playing_state");
    } catch {
      return;
    }
    told(state.track ?? null);
    if (!inView()) return;
    paintNow(state.track);
    paintPlayers(state.players ?? []);
    paintSources(state.sources ?? []);
    if (state.note && !note.textContent) note.textContent = state.note;
  }
  setInterval(refresh, 2000);
  document.addEventListener("page-shown", refresh);
  addEventListener("focus", refresh);

  return {
    get: () => cfg,
    refresh,
    // the corners page moved it or switched it on or off (already saved)
    set(prefs) {
      cfg = { ...cfg, ...prefs };
    },
    show(saved) {
      // coming to the front reloads settings: not over a change just made
      if (performance.now() - changedAt < 1000) return;
      cfg = { ...NP_DEFAULTS, ...(saved ?? {}) };
      paint();
      refresh();
    },
  };
}

const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
