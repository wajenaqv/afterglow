// The Settings window: a sidebar of pages (sidebar.js), one shown at a time,
// chosen by the URL hash.
//
// In the app every change goes straight to Rust (invoke):
//   settings.rs   get_settings, set_wallpaper, set_fps, set_renderer, set_theme
//   extras.rs     set_rotation, save_png, open_stills_folder, open_link
//   apps.rs       apps_state, set_app, add_app, … (appspage.js)
//   signals.rs    send_signal, unread_by_app
//   awake.rs      awake_state, awake_apps, set_awake, set_awake_now (awakepage.js)
//   jobs.rs       jobs_state, set_jobs, forget_job, try_job; claude.rs connect_claude (jobspage.js)
//   edge.rs       set_edge, try_edge (edgepage.js)
//   hover.rs      set_corner, hover_state, set_hover, set_quiet_now (cornerspage.js)
//   host.rs       power_state, set_paused (powerpage.js)
//   tray.rs       set_pausing, autostart_state, set_autostart
//   connectors/   connectors_state, set_connector, accounts_state, set_client,
//                 account_sign_in, account_sign_out
// Opened in a plain browser (bun run dev, localhost:5173), a stand-in keeps
// the settings in localStorage so the page can be designed there.

import "@fontsource/jetbrains-mono/400.css";
import "@fontsource/jetbrains-mono/700.css";
import { WALLPAPERS, HUE_NAMES, TAGS, DETAILS, queryFor } from "./wallpapers/catalog.js";
import { describe } from "./wallpapers/gpu.js";
import { startApps } from "./appspage.js";
import { startPower, attempt } from "./powerpage.js";
import { startAwake } from "./awakepage.js";
import { startEdge } from "./edgepage.js";
import { startCorners, layoutOf } from "./cornerspage.js";
import { startWelcome } from "./welcomepage.js";
import { startJobs } from "./jobspage.js";
import { startActivity } from "./activitypage.js";
import { startClock } from "./clockpage.js";
import { startNowPlaying } from "./nowplayingpage.js";
import { startSidebar } from "./sidebar.js";
import { startWallPage } from "./wallpage.js";
import "./wallpage.css";
import markSvg from "../assets/icon/mark.svg?raw";
import { startTerminal, paintStatus } from "./terminal.js";
import { loadFrame, frameUrl } from "./frames.js";
import { livePics } from "./livepics.js";
import { startStills } from "./stills.js";

const IN_APP = "__TAURI_INTERNALS__" in window;
const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];

// ---- talking to Rust (or the browser stand-in) ----
async function invoke(cmd, args = {}) {
  if (IN_APP) return (await import("@tauri-apps/api/core")).invoke(cmd, args);
  return standIn(cmd, args);
}
function standIn(cmd, a) {
  let s = {};
  try {
    s = JSON.parse(localStorage.getItem("afterglow:settings")) ?? {};
  } catch {}
  const save = () => {
    try {
      localStorage.setItem("afterglow:settings", JSON.stringify(s));
    } catch {}
  };
  switch (cmd) {
    case "get_settings":
      return s;
    case "set_wallpaper":
      s.wallpaper = a.id;
      s.options = { ...(s.options ?? {}), [a.id]: a.options };
      return save();
    case "set_fps":
      s.fps = a.fps;
      return save();
    case "set_renderer":
      s.renderer = a.renderer;
      return save();
    case "set_clock":
      if (a.clock.corner === (s.now_playing?.corner ?? "bottom-right")) throw "now playing is in that corner";
      s.clock = a.clock;
      return save();
    case "set_now_playing":
      if (a.prefs.corner === (s.clock?.corner ?? "top-right")) throw "the clock is in that corner";
      s.now_playing = a.prefs;
      return save();
    // a sample song, so the now playing page can be designed here
    case "now_playing_state":
      return {
        prefs: s.now_playing ?? {},
        track: { player: "spotify", player_name: "Spotify", title: "Low Tide", artist: "Harbour Lights", album: "", playing: true, position_ms: 30000, length_ms: 214000, at: Date.now(), cover: "", song: "sample" },
        players: [{ id: "spotify", name: "Spotify", shown: true }, { id: "chrome", name: "Chrome", shown: !(s.now_playing?.hidden ?? []).includes("chrome") }],
        sources: /Mac/.test(navigator.userAgent) ? [{ id: "spotify", name: "Spotify", state: "allowed", text: "allowed" }, { id: "music", name: "Music", state: "not-running", text: "not running; macOS asks once when it's open" }] : [],
        note: "",
      };
    case "now_playing_toggle":
      return null;
    case "set_theme":
      s.theme = a.theme;
      return save();
    case "set_echo":
      s.echo = a.on;
      return save();
    case "set_oled":
      s.oled = a.on;
      s.oled_minutes = a.minutes;
      return save();
    case "set_check_updates":
      s.check_updates = a.on;
      return save();
    case "update_state":
      return { state: "ready", version: "9.9.9", text: "9.9.9 is ready: restart to update" };
    case "set_rotation":
      s.rotate = { on: a.on, minutes: a.minutes, walls: a.walls };
      return save();
    case "set_pausing":
      Object.assign(s, { pause_covered: a.covered, pause_fullscreen: a.fullscreen, pause_on_battery: a.battery, quiet_dnd: a.quietDnd });
      return save();
    // sample connectors, so the apps page and its guides can be designed here
    // (localStorage afterglow:listener = denied | ask | unsupported shows those)
    case "connectors_state": {
      const on = s.connectors ?? {};
      const listen = localStorage.getItem("afterglow:listener") ?? "ok";
      const text = { ok: "watching", denied: 'Turn on AfterGlow under "Allow apps to access your notifications". This page notices by itself.', ask: "Choose Allow when Windows asks.", unsupported: "This PC doesn't let this version of AfterGlow see notifications. The connections below still work." }[listen];
      return [
        { id: "notifications", name: "Windows notifications", on: !!on.notifications, status: { state: listen, text } },
        { id: "gmail", name: "Gmail", on: !!on.gmail, status: { state: "setup", text: "not signed in" } },
        { id: "outlook", name: "Outlook", on: !!on.outlook, status: { state: "setup", text: "not signed in" } },
        { id: "spotify", name: "Spotify", on: !!on.spotify, status: { state: "setup", text: "not signed in" } },
        { id: "steam", name: "Steam", on: !!on.steam, status: { state: "ok", text: "watching for Steam chat messages" } },
      ];
    }
    case "set_connector":
      s.connectors = { ...(s.connectors ?? {}), [a.id]: a.on };
      return save();
    case "set_client":
    case "account_sign_in":
    case "account_sign_out":
    case "preview_app":
    case "send_signal":
      return null;
    case "set_steam":
      s.steam = { messages: a.messages, online: a.online, playing: a.playing, steamid: a.steamid };
      return save();
    case "apps_state": {
      const app = (source, name, own_colour, waiting, min, allowed = true) => ({ source, name, allowed, on_new: "pulse", colour: "", own_colour, count: true, seen: min ? Date.now() - min * 60000 : 0, waiting });
      const sample = [app("whatsapp", "WhatsApp", "#25d366", 2, 3), app("discord", "Discord", "#5865f2", 1, 20), app("slack", "Slack", "#e01e5a", 0, 1500), app("onedrive", "OneDrive", "#33ff99", 0, 90, false), app("snipping-tool", "Snipping Tool", "#33ff99", 1, 60, false)];
      return { new_apps_blocked: !!s.newBlocked, setup_done: !!s.setupDone, apps: [...sample, ...(s.added ?? [])].map((x) => ({ ...x, ...(s.appChoices?.[x.source] ?? {}) })) };
    }
    case "set_app":
      s.appChoices = { ...(s.appChoices ?? {}), [a.source]: { allowed: a.allowed, on_new: a.onNew, colour: a.colour, count: a.count } };
      return save();
    case "add_app": {
      const source = a.name.trim().toLowerCase().replace(/[^a-z0-9]+/g, "-");
      s.added = [...(s.added ?? []), { source, name: a.name.trim(), allowed: true, on_new: "pulse", colour: "", own_colour: "#33ff99", count: true, seen: 0, waiting: 0 }];
      save();
      return source;
    }
    case "set_new_apps":
      s.newBlocked = a.blocked;
      return save();
    case "finish_apps_setup":
      s.setupDone = true;
      return save();
    case "finish_setup":
      s.setupDone = true;
      s.setup_done = true;
      return save();
    case "accounts_state":
      return ["gmail", "outlook", "spotify"].map((id) => ({ id, client_id: "", has_secret: false, signed_in: false }));
    case "steam_state":
      return { messages: true, online: false, playing: false, steamid: "", has_key: false, can_messages: true, ...(s.steam ?? {}) };
    case "unread_by_app":
      return {};
    // sample signals, so the activity page can be designed here
    case "activity_log": {
      const now = Date.now();
      let id = 0;
      const e = (ago, source, kind, count, outcome, colour = "") => ({ id: id++, at: now - ago * 1000, source, kind, count, outcome, colour });
      return [
        e(8, "slack", "new", null, "pulse", "#e01e5a"),
        e(8, "slack", "unread", 2, "counted"),
        e(95, "whatsapp", "new", null, "held-away", "#25d366"),
        e(120, "discord", "new", null, "held-dnd", "#5865f2"),
        e(140, "spotify", "new", null, "flash"),
        e(300, "onedrive", "new", null, "blocked"),
        e(420, "whatsapp", "new", null, "replayed", "#25d366"),
        e(86400 * 2, "steam", "new", null, "pulse", "#66c0f4"),
      ];
    }
    case "wall_drawing":
      return { renderer: "gpu", on: "NVIDIA GeForce RTX 4070", why: "", monitors: 2 };
    case "power_state":
      return { paused: !!s.paused, screens: [{ w: 2560, h: 1440, reason: s.paused ? "you" : "", renderer: "gpu" }, { w: 1080, h: 1920, reason: s.paused ? "you" : "covered", renderer: "cpu" }], has_battery: false, os: /Mac/.test(navigator.userAgent) ? "macos" : "windows", cpu: 1.24 };
    case "set_jobs":
      s.jobs = a.jobs;
      return save();
    case "try_job":
    case "forget_job":
      return null;
    case "connect_claude":
      s.claude = a.on;
      return save();
    case "jobs_state":
      return { claude: s.claude ? "on" : "off", jobs: [{ id: "1", name: "Claude northlight", state: "needs", secs: 40 }, { id: "2", name: "cargo", state: "running", secs: 312 }, { id: "3", name: "ffmpeg", state: "done", secs: 4000 }] };
    case "set_edge":
      s.edge = a.edge;
      return save();
    case "set_hover":
      s.hover = { ...a.hover, corners: s.hover?.corners ?? {} };
      return save();
    case "set_corner": {
      // hover.rs place + apply, in short
      const m = layoutOf(s);
      const here = m[a.corner];
      const was = Object.keys(m).find((c) => m[c] === a.thing && c !== a.corner);
      if (a.thing && was) {
        if (here) m[was] = here;
        else delete m[was];
      }
      if (a.thing) m[a.corner] = a.thing;
      else delete m[a.corner];
      const at = (t) => Object.keys(m).find((c) => m[c] === t);
      s.clock = { ...(s.clock ?? {}), on: !!at("clock"), corner: at("clock") ?? s.clock?.corner ?? "top-right" };
      s.now_playing = { ...(s.now_playing ?? {}), on: !!at("playing"), corner: at("playing") ?? s.now_playing?.corner ?? "bottom-right" };
      if (s.clock.corner === s.now_playing.corner) {
        const other = ["top-right", "top-left", "bottom-right", "bottom-left"].find((c) => c !== s.clock.corner);
        if (s.clock.on) s.now_playing.corner = other;
        else s.clock.corner = other;
      }
      s.hover = { ...(s.hover ?? {}), corners: Object.fromEntries(Object.entries(m).filter(([, t]) => t !== "clock" && t !== "playing")) };
      save();
      return layoutOf(s);
    }
    case "set_quiet_now":
      s.quietNow = a.on ? { on: true, minutes: a.minutes } : null;
      return save();
    case "calendar_state":
      return {
        accounts: [
          { id: "gmail", name: "Google", set_up: true, signed_in: true, problem: "" },
          { id: "outlook", name: "Outlook", set_up: false, signed_in: false, problem: "" },
        ],
        status: "",
        count: 4,
      };
    case "hover_state":
      return { quiet: !!s.quietNow, quiet_left: s.quietNow?.minutes || null, paused: !!s.paused, awake: false, media: null, waiting: 3, list: [{ name: "Slack", colour: "#e01e5a", count: 1, kind: "", at: Date.now() - 22 * 60000 }, { name: "WhatsApp", colour: "#25d366", count: 3, kind: "", at: Date.now() - 4 * 60000 }, { name: "Claude northlight", colour: "#ffb340", count: null, kind: "needs", at: 0 }], meetings: (() => { const n = Date.now(), m = 60000; return [{ start: n - 120 * m, end: n - 90 * m, title: "inbox zero", all_day: false, day: "" }, { start: n + 12 * m, end: n + 27 * m, title: s.hover?.cal_titles === "busy" ? "busy" : "standup", all_day: false, day: "" }, { start: n + 100 * m, end: n + 160 * m, title: s.hover?.cal_titles === "busy" ? "busy" : "design review", all_day: false, day: "" }]; })(), calendar_status: "", prefs: s.hover ?? { corners: {}, quiet_minutes: 60 } };
    case "set_awake":
      s.awake = a.awake;
      return save();
    case "set_awake_now":
      s.awakeNow = a.choice;
      return save();
    case "awake_state": {
      const choice = s.awakeNow ?? "off";
      const app = s.awake?.apps?.[0];
      return { choice, held: choice !== "off" || !!app, battery: false, reason: choice !== "off" ? "you turned it on" : app ? `${app.name} is running` : "", minutes: 42, left: Number(choice) || null, error: null };
    }
    case "awake_apps":
      return [["obs64", true], ["Overwatch", true], ["blender", true], ["handbrake", false]].map(([name, windowed]) => ({ id: `${name.toLowerCase()}.exe`, name, windowed, front: false }));
    case "set_paused":
      s.paused = a.on;
      return save();
    case "clear_activity":
      return null;
    case "autostart_state":
    case "set_autostart":
      return false;
    default:
      throw new Error("open Settings from the AfterGlow tray for this");
  }
}

// ---- the sidebar: the app icon's smooth AG (scripts/icon.js), fading in the
// theme's mark colours (themes.css) ----
$("#mark").innerHTML = markSvg;

// ---- status lines with an on/off switch: the whole box flips it, like a
// checkbox line (corners, apps, edge, jobs). The keyboard uses the switch
// itself; other buttons or links in the box keep their own click. ----
document.addEventListener("click", (e) => {
  const line = e.target.closest(".status-line");
  const sw = line?.querySelector(".sl-switch");
  if (!sw || e.target.closest("button, a, input, select")) return;
  sw.click();
});

// ---- pages ----
const PAGES = ["welcome", "wallpaper", "corners", "edge", "apps", "awake", "jobs", "activity", "performance", "general"];
// Settings opened on a page by the app (the first start after installing: welcome)
if (!location.hash && window.__AFTERGLOW_PAGE__ && PAGES.includes(window.__AFTERGLOW_PAGE__)) history.replaceState(null, "", `#${window.__AFTERGLOW_PAGE__}`);
let welcomePage = null; // made further down
// the pages that went into corners: their links open corners at that thing
const FOLDED = { clock: "clock", playing: "playing", hover: "list" };
function show() {
  const [first, sub] = location.hash.slice(1).split("/");
  const old = FOLDED[first];
  if (old) {
    cornersPage?.pick(old);
    return location.replace("#corners");
  }
  const page = PAGES.includes(first) ? first : "wallpaper";
  if (page === "welcome") welcomePage?.show();
  else welcomePage?.leave();
  for (const s of $$("main > section")) s.hidden = s.dataset.page !== page;
  for (const a of $$(".side a")) a.setAttribute("aria-current", a.dataset.page === page ? "page" : "false");
  $("#cmd").textContent = page;
  document.body.dataset.page = page;
  $("main").scrollTop = 0;
  // #wallpaper/<id>: that wallpaper's own page (wallpage.js); anything else closes it
  wallPage.route(page === "wallpaper" ? decodeURIComponent(sub ?? "") || null : null);
  syncPreviews(); // the cards' previews, if they're showing now
  document.dispatchEvent(new Event("page-shown")); // appspage, powerpage, activitypage
}
addEventListener("hashchange", show);

let settings = { wallpaper: "jellyfish", options: {}, renderer: "auto" };

// =========================== wallpaper ===========================
const cards = new Map(); // id -> { el, preview, selects, button }

function optionsOf(card) {
  const o = {};
  for (const [key, sel] of card.selects) {
    if (sel.type === "color") {
      // a colour only counts while its menu asks for it; without the #, it's URL-safe
      const [other, value] = sel.when;
      if (card.selects.get(other)?.value === value) o[key] = sel.value.slice(1);
    } else if (sel.value) o[key] = sel.value;
  }
  return o;
}

// The big jellyfish's colour menu names the colours of the chosen palette
function nameHues(card) {
  const hue = card.selects.get("hue");
  if (!hue) return;
  const names = HUE_NAMES[card.selects.get("tint")?.value ?? ""] ?? HUE_NAMES[""];
  [...hue.options].slice(1).forEach((opt, i) => {
    opt.textContent = names[i] ?? "";
    opt.hidden = !names[i];
  });
  if (hue.selectedOptions[0]?.hidden) hue.selectedIndex = 0;
}

function previewSrc(id, options) {
  const q = queryFor(options);
  return `/wallpapers/${id}.html?preview&hover=0${q ? `&${q}` : ""}`;
}
// A card shows a still (stills.js); only the card under the cursor (or with
// the keyboard's focus) runs its wallpaper live, one at a time (owner,
// 2026-12-03: a grid of live wallpapers made scrolling crawl). Both are drawn
// natively when the app can (previews.rs, DEC-3: stills that animate on
// hover, frames copied into the page), else by the web wallpaper as before.
const pics = livePics({ invoke, inApp: IN_APP });
// the options as the native wallpaper takes them (its web query, and the renderer)
function nativeQuery(options) {
  const render = settings.renderer && settings.renderer !== "auto" ? `render=${settings.renderer}` : "";
  return [queryFor(options), render].filter(Boolean).join("&");
}
const nativeStill = async (id, options, size) => ({ blob: await pics.still(id, nativeQuery(options), size.w, size.h, size.at), w: size.w, h: size.h });
const cardStills = startStills({ render: (id, options, size) => nativeStill(id, options, size).catch(() => renderStill(id, options, size)), visible: () => !!$("#cards").offsetWidth });
$("main").addEventListener("scroll", () => cardStills.resume(), { passive: true });
let liveCard = null, liveTimer = 0;
function setPreview(card, url) {
  card.want = url;
  card.stillKey = `${url}|${settings.renderer ?? "auto"}`;
  cardStills.want(card);
  if (liveCard === card) {
    // options changed while it's live: start it again with them
    stopLive(card);
    goLive(card);
  }
}
function syncPreviews() {
  if (!$("#cards").offsetWidth) stopLive();
  else cardStills.resume();
}
function goLive(card) {
  clearTimeout(liveTimer);
  liveTimer = setTimeout(async () => {
    if (liveCard === card || !card.want) return;
    stopLive();
    liveCard = card;
    if (!(await nativeLive(card)) && liveCard === card) loadFrame(card.preview, card.want);
  }, 200); // passing over a card on the way somewhere doesn't start it
}
// The card's wallpaper drawn natively on a canvas over its still (livepics.js),
// at the card's own pixels. False when it can't be: its frame shows the web one.
async function nativeLive(card) {
  if (!IN_APP) return false;
  if (!card.canvas) {
    card.canvas = document.createElement("canvas");
    card.canvas.className = "live-frame";
    card.img.after(card.canvas);
  }
  const w = Math.max(16, Math.min(960, Math.round(card.img.getBoundingClientRect().width * devicePixelRatio)));
  card.canvas.width = w;
  card.canvas.height = Math.round((w * 9) / 16);
  card.native = true;
  const ok = await pics.live(card.canvas, card.id, nativeQuery(card.options()), () => liveCard === card && card.el.classList.add("live"));
  if (!ok) card.native = false;
  return ok;
}
function stopLive(card = liveCard) {
  clearTimeout(liveTimer);
  if (!card || card !== liveCard) return;
  liveCard = null;
  card.el.classList.remove("live");
  if (card.native) {
    card.native = false;
    pics.stop();
  }
  loadFrame(card.preview, "about:blank");
}

function markShowing() {
  for (const [id, card] of cards) {
    const on = settings.wallpaper === id;
    card.el.classList.toggle("on", on);
    card.button.textContent = on ? "showing now" : "use it";
    card.button.disabled = on;
    card.button.setAttribute("aria-pressed", String(on));
  }
}

async function choose(id) {
  const options = optionsOf(cards.get(id));
  await invoke("set_wallpaper", { id, options });
  settings.wallpaper = id;
  settings.options = { ...settings.options, [id]: options };
  markShowing();
  wallPage.refresh(id);
  paintStatus();
}

// A card is small: a live preview, the name, one line. A click opens that
// wallpaper's own page (wallpage.js, #wallpaper/<id>) with the rest: a big live
// preview, what it is, use it / save a still, its options and how it reacts
// (catalog.js DETAILS). Each wallpaper's details are built once, inside that
// page, and only the open one shows (terminal.js turns every select already in
// the page into a cycler when it starts).
let savedFps = 30;
const wallPage = startWallPage({
  cards,
  choose: (id) => choose(id),
  name: (id) => WALLPAPERS.find((w) => w.id === id)?.name ?? id,
  // the big preview at 20 fps at most; the full window at the saved frame rate
  src: (id, full) => {
    const q = queryFor(optionsOf(cards.get(id)));
    const render = settings.renderer && settings.renderer !== "auto" ? `&render=${settings.renderer}` : "";
    return `/wallpapers/${id}.html?fps=${full ? savedFps : Math.min(20, savedFps)}${render}${q ? `&${q}` : ""}`;
  },
});
// "2/5" beside each selector: which choice of how many
function positions(card) {
  for (const sel of card.selects.values()) {
    if (sel.type === "color") {
      const [other, value] = sel.when;
      sel.closest("label").hidden = card.selects.get(other)?.value !== value;
      continue;
    }
    const shown = [...sel.options].filter((o) => !o.hidden);
    sel.closest("label").dataset.pos = `${shown.indexOf(sel.selectedOptions[0]) + 1}/${shown.length}`;
  }
}
const reactsRow = (label, text) => (text ? `<dt>${label}</dt><dd>${text}</dd>` : "");
// try it on the preview: the reactions a wallpaper lists (catalog.js reacts) get a button
const TRY = { pulse: ["message", "message"], lanterns: ["waiting", "waiting"], count: ["count", "+3 unread"], flash: ["flash", "flash"] };

for (const w of WALLPAPERS) {
  const d = DETAILS[w.id] ?? {};
  const el = document.createElement("article");
  el.className = "card";
  el.tabIndex = 0;
  el.innerHTML = `
    <div class="preview"><img alt="" /><iframe title="${w.name} preview" tabindex="-1" src="about:blank"></iframe></div>
    <div class="body">
      <h3>${w.name}</h3>
      <p class="dim about">${w.about}</p>
    </div>`;
  const detail = document.createElement("div");
  detail.className = "wall-detail";
  detail.hidden = true;
  const tries = (w.reacts ?? []).filter((r) => TRY[r]).map((r) => `<button type="button" class="wd-try" data-try="${TRY[r][0]}">${TRY[r][1]}</button>`);
  detail.innerHTML = `
    <div class="wd-title"><h3>${w.name}</h3><span class="dim wd-tag">${w.tag ?? ""}</span></div>
    <p class="long">${d.about ?? w.about}</p>
    <div class="actions"><button type="button" class="use"></button> <button type="button" class="still">save a still</button> <span class="dim wd-note" role="status"></span></div>
    <div class="wd-cols">
      <div class="wd-setup"><h4>set it up</h4><div class="opts"></div>${w.options.length ? "" : '<p class="dim wd-none">nothing to set</p>'}</div>
      <div class="wd-reacts">
        <h4>how it reacts</h4>
        <dl>${reactsRow("new message", d.message)}${reactsRow("waiting apps", d.waiting)}${reactsRow("many unread", d.many)}${reactsRow("flash", d.flash)}${reactsRow("hover", d.hover)}${tries.length ? `<dt>try it</dt><dd class="wd-tries">${tries.join(" ")} <span class="dim wd-try-note" role="status"></span></dd>` : ""}</dl>
      </div>
    </div>`;
  const opts = $(".opts", detail);
  const selects = new Map();
  for (const o of w.options) {
    const label = document.createElement("label");
    label.innerHTML = `<span class="dim">${o.label}</span>`;
    const sel = document.createElement(o.type === "color" ? "input" : "select");
    if (o.type === "color") Object.assign(sel, { type: "color", value: o.value, when: o.when });
    else for (const [value, text] of o.choices) sel.add(new Option(text, value));
    label.append(sel);
    opts.append(label);
    selects.set(o.key, sel);
  }
  el.dataset.tag = w.tag ?? "";
  el.dataset.id = w.id;
  const card = { id: w.id, el, preview: $("iframe", el), img: $(".preview img", el), selects, button: $(".use", detail), detail, options: () => optionsOf(card) };
  // live only while the cursor rests on it (or it has the keyboard's focus)
  el.addEventListener("pointerenter", () => goLive(card));
  el.addEventListener("pointerleave", () => stopLive(card));
  el.addEventListener("focus", () => goLive(card));
  el.addEventListener("blur", () => stopLive(card));
  card.preview.addEventListener("load", () => card.el.classList.toggle("live", liveCard === card && frameUrl(card.preview) === card.want));
  cards.set(w.id, card);
  for (const sel of selects.values())
    sel.addEventListener("change", () => {
      nameHues(card);
      positions(card);
      setPreview(card, previewSrc(w.id, optionsOf(card)));
      wallPage.refresh(w.id); // its own page, if that's open
      if (settings.wallpaper === w.id) choose(w.id); // the one showing changes straight away
    });
  card.button.addEventListener("click", () => choose(w.id));
  $(".still", detail).addEventListener("click", (e) => saveStill(w.id, e.currentTarget, $(".wd-note", detail)));
  const open = () => (location.hash = `#wallpaper/${w.id}`);
  el.addEventListener("click", open);
  el.addEventListener("keydown", (e) => e.target === el && (e.key === "Enter" || e.key === " ") && (e.preventDefault(), open()));
  $("#cards").append(el);
  wallPage.details.append(detail);
}

// Tabs over the cards (the list had grown long): all, or one kind of
// wallpaper (catalog.js TAGS, each card's data-tag); the choice is remembered
const TAB_KEY = "afterglow:wallpaper-tab";
const tabsEl = $("#wall-tabs");
function showTab(tag) {
  for (const b of tabsEl.children) b.setAttribute("aria-selected", String(b.dataset.tag === tag));
  for (const el of $("#cards").children) el.hidden = !!tag && el.dataset.tag !== tag;
  localStorage.setItem(TAB_KEY, tag);
}
for (const tag of ["", ...TAGS]) {
  const b = document.createElement("button");
  b.type = "button";
  b.dataset.tag = tag;
  b.setAttribute("role", "tab");
  b.textContent = tag || "all";
  b.title = `${[...$("#cards").children].filter((el) => !tag || el.dataset.tag === tag).length} wallpapers`;
  b.addEventListener("click", () => showTab(tag));
  tabsEl.append(b);
}
const savedTab = localStorage.getItem(TAB_KEY) ?? "";
showTab(["", ...TAGS].includes(savedTab) ? savedTab : "");

// A preview only runs while you can see it: on screen, with this window in
// front. (Each is a whole wallpaper; a dozen kept drawing behind other windows.)
const onScreen = new WeakMap(); // iframe -> bool
const previewFrames = () => $$(".preview iframe");
// While the page scrolls every preview holds still, and they carry on 0.25 s
// after it stops: the previews run on this window's own thread, so a dozen
// drawing made scrolling the wallpaper grid crawl (owner, 2026-12-03).
let scrolling = false, scrollTimer = 0;
function tellPreview(f) {
  const value = scrolling || document.hidden || !document.hasFocus() || onScreen.get(f) === false;
  if (f.dataset.paused === String(value)) return;
  f.dataset.paused = String(value);
  f.contentWindow?.postMessage({ type: "paused", value }, location.origin);
}
$("main").addEventListener(
  "scroll",
  () => {
    if (!scrolling) {
      scrolling = true;
      previewFrames().forEach(tellPreview);
    }
    clearTimeout(scrollTimer);
    scrollTimer = setTimeout(() => {
      scrolling = false;
      previewFrames().forEach(tellPreview);
    }, 250);
  },
  { passive: true },
);
const seenPreviews = new IntersectionObserver((entries) => {
  for (const e of entries) {
    onScreen.set(e.target, e.isIntersecting);
    tellPreview(e.target);
  }
});
for (const f of previewFrames()) {
  seenPreviews.observe(f);
  f.addEventListener("load", () => {
    delete f.dataset.paused; // a new page starts running: tell it again
    tellPreview(f);
  });
}
for (const type of ["focus", "blur"]) addEventListener(type, () => previewFrames().forEach(tellPreview));
document.addEventListener("visibilitychange", () => previewFrames().forEach(tellPreview));

// Previews render at 960x540 and are scaled to fit their card
const fit = new ResizeObserver((entries) => {
  for (const e of entries) e.target.style.setProperty("--k", String(e.contentRect.width / 960));
});
$$(".preview").forEach((p) => fit.observe(p));

// ---- rotation: every N minutes, through the ticked wallpapers ----
const rotateOn = $("#rotate-on");
const rotateMinutes = $("#rotate-minutes");
const rotateWalls = $("#rotate-walls");
const stillNote = $("#still-note");
for (const w of WALLPAPERS) {
  const label = document.createElement("label");
  label.innerHTML = `<input type="checkbox" value="${w.id}" checked /> ${w.name}`;
  rotateWalls.append(label);
}
const wallBoxes = () => $$("input", rotateWalls);
async function saveRotation() {
  const walls = wallBoxes().filter((b) => b.checked).map((b) => b.value);
  rotateWalls.hidden = !rotateOn.checked;
  try {
    // all ticked is sent as "all of them" (also any added later)
    await invoke("set_rotation", { on: rotateOn.checked, minutes: Number(rotateMinutes.value), walls: walls.length === WALLPAPERS.length ? [] : walls });
  } catch (e) {
    stillNote.textContent = String(e);
  }
}
[rotateOn, rotateMinutes, ...wallBoxes()].forEach((el) => el.addEventListener("change", saveRotation));
// the clock and the now-playing card never share a corner: each page greys out the other's
let cornersPage = null; // made further down (corners)
const clockPage = startClock({ invoke, settings: () => settings, changed: () => cornersPage?.redraw() }); // clockpage.js

// OLED care on or off (settings.rs set_oled)

function showRotation(r = {}) {
  rotateOn.checked = !!r.on;
  rotateMinutes.value = String(r.minutes ?? 10);
  const walls = r.walls ?? [];
  wallBoxes().forEach((b) => (b.checked = !walls.length || walls.includes(b.value)));
  rotateWalls.hidden = !rotateOn.checked;
}

// ---- stills: the wallpaper rendered once at the screen's real size ----
// (a hidden iframe with ?still sends one frame back as a PNG)
let stillN = 0;
// size: { w, h, at } for a card's still (stills.js), else the screen's size at a random moment
function renderStill(id, options, size = null) {
  const w = size?.w ?? Math.round(screen.width * devicePixelRatio);
  const h = size?.h ?? Math.round(screen.height * devicePixelRatio);
  const n = String(++stillN);
  const at = size?.at ?? Math.round(40 + Math.random() * 4000);
  const q = queryFor(options);
  const frame = document.createElement("iframe");
  frame.className = "still-frame";
  frame.style.width = `${w}px`;
  frame.style.height = `${h}px`;
  frame.tabIndex = -1;
  frame.setAttribute("aria-hidden", "true");
  return new Promise((resolve, reject) => {
    const done = (fn, v) => {
      removeEventListener("message", onMessage);
      clearTimeout(timer);
      frame.remove();
      fn(v);
    };
    const onMessage = (e) => {
      if (e.origin !== location.origin || e.data?.still !== n) return;
      e.data.blob ? done(resolve, { blob: e.data.blob, w, h }) : done(reject, new Error("the wallpaper sent no picture"));
    };
    const timer = setTimeout(() => done(reject, new Error("the still took too long")), 30000);
    addEventListener("message", onMessage);
    const render = settings.renderer && settings.renderer !== "auto" ? `&render=${settings.renderer}` : "";
    frame.src = `/wallpapers/${id}.html?still=${n}&at=${at}&hover=0${q ? `&${q}` : ""}${render}`;
    document.body.append(frame);
  });
}
async function toBase64(blob) {
  const bytes = new Uint8Array(await blob.arrayBuffer());
  let s = "";
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}
async function saveStill(id, button, note = stillNote) {
  const options = optionsOf(cards.get(id));
  button.disabled = true;
  button.textContent = "rendering…";
  try {
    // drawn natively at the screen's physical size (extras.rs save_still); the
    // page renders it itself (below) when the wallpaper is a web one here
    if (IN_APP) {
      const render = settings.renderer && settings.renderer !== "auto" ? `render=${settings.renderer}` : "";
      const query = [queryFor(options), render].filter(Boolean).join("&");
      const still = await invoke("save_still", { id, query, at: Math.round(40 + Math.random() * 4000) });
      if (still.path) {
        note.textContent = `saved ${still.path}`;
        return;
      }
    }
    const { blob, w, h } = await renderStill(id, options);
    const name = ["afterglow", id, options.tint, `${w}x${h}`, Date.now().toString(36)].filter(Boolean).join("-");
    if (IN_APP) {
      note.textContent = `saved ${await invoke("save_png", { name, data: await toBase64(blob) })}`;
    } else {
      const a = document.createElement("a");
      a.href = URL.createObjectURL(blob);
      a.download = `${name}.png`;
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 5000);
      note.textContent = `downloaded ${name}.png`;
    }
  } catch (e) {
    note.textContent = `couldn't save a still: ${e.message ?? e}`;
  } finally {
    button.disabled = false;
    button.textContent = "save a still";
  }
}
$("#open-stills").addEventListener("click", () => invoke("open_stills_folder").catch((e) => (stillNote.textContent = String(e))));

// =========================== apps ===========================
startApps({ invoke, inApp: IN_APP }); // appspage.js

// ---- try it: the simulator (signals.rs send_signal) ----
// The "waiting" buttons keep their own count, sent as the "simulator" app's
// unread count (added to any real apps' counts)
let simWaiting = 0;
const waitingNote = $("#waiting");
async function sendSignal(signal) {
  try {
    await invoke("send_signal", { signal });
  } catch (e) {
    waitingNote.textContent = String(e);
  }
}
$$("[data-signal]").forEach((b) => b.addEventListener("click", () => sendSignal(JSON.parse(b.dataset.signal))));
$$("[data-waiting]").forEach((b) =>
  b.addEventListener("click", () => {
    simWaiting = Number(b.dataset.waiting) === 0 ? 0 : simWaiting + Number(b.dataset.waiting);
    waitingNote.textContent = simWaiting ? `${simWaiting} waiting` : "";
    sendSignal(simWaiting ? { source: "simulator", kind: "unread", count: simWaiting } : { source: "simulator", kind: "clear" });
  }),
);

// =========================== activity ===========================
startActivity({ invoke }); // activitypage.js

// =========================== power (and the quiet rule on apps) ===========================
const power = startPower({ invoke, inApp: IN_APP }); // powerpage.js
const awakePage = startAwake({ invoke, inApp: IN_APP }); // awakepage.js
const jobsPage = startJobs({ invoke, inApp: IN_APP }); // jobspage.js
const edgePage = startEdge({ invoke }); // edgepage.js
const playingPage = startNowPlaying({ invoke, changed: () => cornersPage?.redraw(), track: (t) => cornersPage?.setTrack(t) }); // nowplayingpage.js
cornersPage = startCorners({ invoke, pics, query: (options) => nativeQuery(options), settings: () => settings, clockPage, playingPage }); // cornerspage.js
welcomePage = startWelcome({
  invoke,
  pics,
  query: () => nativeQuery({}),
  choose: (id) => choose(id),
  settings: () => settings,
  done: () => {
    location.hash = "#wallpaper";
    load().catch(() => {});
  },
}); // welcomepage.js
if (location.hash === "#welcome") welcomePage.show();
const powerNote = $("#power-note");
const pauseBoxes = $$("[data-pause]");
const pauseBox = (k) => pauseBoxes.find((b) => b.dataset.pause === k).checked;
pauseBoxes.forEach((b) =>
  b.addEventListener("change", () =>
    attempt(
      invoke("set_pausing", { covered: pauseBox("covered"), fullscreen: pauseBox("fullscreen"), battery: pauseBox("battery"), quietDnd: pauseBox("quiet_dnd") }),
      () => (b.checked = !b.checked),
      b.dataset.pause === "quiet_dnd" ? $("#quiet-note") : powerNote,
    ),
  ),
);
function showPausing(s) {
  const v = { covered: s.pause_covered, fullscreen: s.pause_fullscreen, battery: s.pause_on_battery, quiet_dnd: s.quiet_dnd };
  pauseBoxes.forEach((b) => (b.checked = v[b.dataset.pause] ?? true));
}
const fpsInputs = $$('input[name="fps"]');
const renderInputs = $$('input[name="render"]');
// a radio that couldn't be saved goes back to the saved choice
fpsInputs.forEach((input) => input.addEventListener("change", () => input.checked && attempt(invoke("set_fps", { fps: Number(input.value) }), load, powerNote)));
renderInputs.forEach((input) =>
  input.addEventListener("change", () => {
    if (!input.checked) return;
    settings.renderer = input.value;
    attempt(invoke("set_renderer", { renderer: input.value }), load, powerNote);
    paintStatus();
  }),
);
// the lines under frame rate and rendering say what the picked option does
const FPS_HINTS = { 30: "Smooth motion; the most work.", 20: "About a third less work, and motion still looks smooth.", 15: "About half the work; a little steppy up close." };
const RENDER_HINTS = { auto: "The graphics card when it can, otherwise the CPU.", gpu: "Always the graphics card.", cpu: "Always the CPU: for old drivers, remote desktop or a virtual machine." };
function paintPerfHints() {
  $("#fps-hint").textContent = FPS_HINTS[fpsInputs.find((i) => i.checked)?.value] ?? "";
  $("#render-hint").textContent = RENDER_HINTS[renderInputs.find((i) => i.checked)?.value] ?? "";
}
[...fpsInputs, ...renderInputs].forEach((input) => input.addEventListener("change", paintPerfHints));
// Echo while waiting (settings.rs set_echo): the wallpapers hear it at once
const echoBox = $("#echo");
echoBox.addEventListener("change", () => attempt(invoke("set_echo", { on: echoBox.checked }), () => (echoBox.checked = !echoBox.checked), $("#echo-note")));
const oledBox = $("#oled");
const oledMinutes = $("#oled-minutes");
function showOled() {
  $("#oled-more").hidden = !oledBox.checked;
}
[oledBox, oledMinutes].forEach((el) =>
  el.addEventListener("change", () => {
    showOled();
    attempt(invoke("set_oled", { on: oledBox.checked, minutes: Number(oledMinutes.value) }), load, powerNote);
  }),
);

// =========================== general ===========================
const generalNote = $("#general-note");
$("#autostart").addEventListener("change", (e) =>
  attempt(invoke("set_autostart", { on: e.target.checked }), () => (e.target.checked = !e.target.checked), generalNote).then((on) => {
    if (typeof on === "boolean") e.target.checked = on;
  }),
);

// =========================== general: updates and about ===========================
if (IN_APP)
  import("@tauri-apps/api/app").then(async ({ getVersion }) => {
    const v = `AfterGlow v${await getVersion()}`;
    $("#version").textContent = v.toLowerCase();
    $("#about-version").textContent = v;
  });
// Updates (updates.rs): what it's doing, read every 2 s while general is showing
const updateText = $("#update-text");
async function showUpdate() {
  const u = await invoke("update_state").catch(() => null);
  if (!u) return;
  updateText.textContent = u.text;
  $("#update-status").dataset.state = u.state === "ready" ? "on" : u.state === "error" ? "warn" : "off";
  $("#update-install").hidden = u.state !== "ready";
  $("#update-check").hidden = ["ready", "off"].includes(u.state);
  $("#update-check").disabled = ["checking", "downloading"].includes(u.state);
}
$("#update-check").addEventListener("click", () => invoke("check_update").then(() => setTimeout(showUpdate, 200)).catch((e) => (updateText.textContent = String(e))));
$("#update-install").addEventListener("click", (e) => {
  e.currentTarget.disabled = true;
  updateText.textContent = "restarting…";
  invoke("install_update").catch((err) => (updateText.textContent = String(err)));
});
$("#check-updates").addEventListener("change", (e) => attempt(invoke("set_check_updates", { on: e.target.checked }), () => (e.target.checked = !e.target.checked), generalNote));
showUpdate();
setInterval(() => !$("#page-general").hidden && !$("#update-install").disabled && showUpdate(), 2000);

$("#open-log").addEventListener("click", () => invoke("open_log").catch((e) => ($("#log-note").textContent = String(e))));
$("#report").addEventListener("click", () => {
  const url = "https://github.com/wajenaqv/afterglow/issues/new";
  if (IN_APP) invoke("open_link", { url }).catch((e) => ($("#log-note").textContent = String(e)));
  else window.open(url, "_blank", "noopener");
});
$("#copy-details").addEventListener("click", async () => {
  const note = $("#log-note");
  try {
    const s = await invoke("get_settings");
    const p = await invoke("power_state");
    const connectors = await invoke("connectors_state");
    const lines = [
      $("#about-version").textContent,
      `system: ${p.os}, ${navigator.userAgent}`,
      `wallpaper: ${s.wallpaper} ${JSON.stringify(s.options?.[s.wallpaper] ?? {})}, ${s.fps} fps, rendering ${s.renderer}`,
      ...p.screens.map((m, i) => `monitor ${i + 1}: ${m.w}x${m.h}, ${m.renderer || "no renderer"}, ${m.reason || "running"}`),
      `graphics: ${describe("auto").text}`,
      `pause: covered ${s.pause_covered}, fullscreen ${s.pause_fullscreen}, battery ${s.pause_on_battery}; quiet ${s.quiet_dnd}; oled ${s.oled}`,
      // only the state: the text can hold a song's name
      `connections: ${connectors.map((c) => `${c.id} ${c.on ? (c.status?.state ?? "starting") : "off"}`).join(", ")}`,
    ];
    await navigator.clipboard.writeText(lines.join("\n"));
    note.textContent = "copied";
  } catch (e) {
    note.textContent = String(e);
  }
});
$$("a[href^='https://']").forEach((a) =>
  a.addEventListener("click", (e) => {
    if (!IN_APP) return;
    e.preventDefault();
    invoke("open_link", { url: a.href });
  }),
);

// ---- the theme (themes.css, settings.rs set_theme) ----
const themeButtons = $$("#themes button");
function showTheme(theme) {
  document.documentElement.dataset.theme = theme;
  themeButtons.forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.v === theme)));
}
themeButtons.forEach((b) =>
  b.addEventListener("click", async () => {
    const before = document.documentElement.dataset.theme;
    showTheme(b.dataset.v);
    try {
      await invoke("set_theme", { theme: b.dataset.v });
      $("#general-note").textContent = "";
    } catch (e) {
      showTheme(before);
      $("#general-note").textContent = String(e);
    }
  }),
);

// =========================== load ===========================
// Fill every page from what's saved. Again when the window comes back to
// the front, so changes made in the tray menu show here too.
let first = true;
async function load() {
  const saved = await invoke("get_settings");
  settings = { wallpaper: saved.wallpaper ?? "jellyfish", options: saved.options ?? {}, renderer: saved.renderer ?? "auto" };
  const fps = String(saved.fps ?? 30);
  savedFps = Number(fps) || 30;
  fpsInputs.forEach((input) => (input.checked = input.value === fps));
  renderInputs.forEach((input) => (input.checked = input.value === settings.renderer));
  paintPerfHints();
  showRotation(saved.rotate);
  showTheme(saved.theme ?? "dark");
  clockPage.show(saved.clock);
  oledBox.checked = saved.oled ?? false;
  echoBox.checked = saved.echo ?? false;
  oledMinutes.value = String(saved.oled_minutes ?? 5);
  showOled();
  $("#check-updates").checked = saved.check_updates ?? true;
  awakePage.show(saved.awake);
  edgePage.show(saved.edge);
  playingPage.show(saved.now_playing);
  cornersPage.show(saved);
  jobsPage.show(saved.jobs);
  showPausing(saved);
  $("#autostart").checked = await invoke("autostart_state");
  if (first) {
    for (const [id, card] of cards) {
      const mine = settings.options[id] ?? {};
      for (const [key, sel] of card.selects) {
        if (sel.type !== "color") sel.value = mine[key] ?? "";
        else if (mine[key]) sel.value = `#${mine[key]}`;
      }
      nameHues(card);
      positions(card);
      setPreview(card, previewSrc(id, optionsOf(card)));
    }
    first = false;
  }
  markShowing();
  wallPage.refresh(); // a page opened from the URL before the options were read; the "use it" line
  paintStatus();
}
addEventListener("focus", () => load().catch(() => {}));
show();

// ---- the terminal look (terminal.js): text controls, the command on the
// prompt line and the status bar ----
const fpsNow = () => fpsInputs.find((i) => i.checked)?.value;
startTerminal({
  invoke,
  status: () => ({
    wallpaper: WALLPAPERS.find((w) => w.id === settings.wallpaper)?.name ?? settings.wallpaper,
    tint: settings.options[settings.wallpaper]?.tint || "",
    fps: fpsNow(),
    // what the wallpapers report, else what this choice should give
    gpu: power.last()?.screens.find((m) => m.renderer)?.renderer === "cpu" ? false : describe(settings.renderer).gpu,
  }),
});
startSidebar({ invoke });
load();
