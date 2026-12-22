// The Settings window's sidebar: the features in two groups, the tools that
// are switched on, and the settings apart at the bottom. A line says something
// only when there's something to know (which wallpaper, how many waiting),
// quietly; green is for what is happening right now. Read again every 3 s, and
// a moment after anything is changed; the tools' words come from toolspage.js.

import { WALLPAPERS } from "./wallpapers/catalog.js";
import { TOOLS } from "./toolspage.js";
import { paint } from "./morph.js";
import { esc } from "./tools/parts.js";

const $ = (sel, root = document) => root.querySelector(sel);
const sum = (o) => Object.values(o ?? {}).reduce((a, n) => a + (Number(n) || 0), 0);

/** page -> what its line says, from what Rust says. Parts that couldn't be read are missing. */
export function states({ settings: s, unread }) {
  const out = {};
  if (s) {
    out.wallpaper = (WALLPAPERS.find((w) => w.id === (s.wallpaper ?? "jellyfish"))?.name ?? s.wallpaper).toLowerCase();
    out.screensaver = s.screensaver?.on ? `${s.screensaver.after} min` : "off";
  }
  if (unread) out.apps = sum(unread) ? `${sum(unread)} waiting` : "";
  return out;
}

export function startSidebar({ invoke }) {
  let running = false;
  let again = false;
  async function refresh() {
    if (document.hidden) return;
    // one at a time, so an older answer never lands on a newer one
    if (running) return void (again = true);
    running = true;
    const get = (cmd) => invoke(cmd).catch(() => null);
    const [settings, unread] = await Promise.all(["get_settings", "unread_by_app"].map(get));
    for (const [page, text] of Object.entries(states({ settings, unread }))) {
      const el = $(`.side a[data-page="${page}"] i`);
      if (el && el.textContent !== text) el.textContent = text;
    }
    running = false;
    if (again) {
      again = false;
      refresh();
    }
  }

  // the tools that are on, A to Z, then the way to the others
  let on = [];
  function tools({ list }) {
    const usable = list.filter((t) => !t.cannot);
    on = usable.filter((t) => t.on).map((t) => t.id);
    const lines = TOOLS.filter(([id]) => on.includes(id)).map(([id, name]) => {
      const t = list.find((x) => x.id === id);
      return `<li><a href="#${id}" data-page="${id}"><span>${name}</span> <i class="${t.live ? "on" : ""}">${esc(t.text)}</i></a></li>`;
    });
    paint($("#side-tool-list"), `${lines.join("")}<li><a href="#tools" data-page="tools"><span>${on.length === usable.length ? "all tools" : "+ more tools"}</span></a></li>`);
    $(".side").classList.toggle("tight", on.length > 4);
    here();
  }
  // the page that's open; a tool that's off has no line of its own
  function here() {
    const page = document.body.dataset.page;
    const line = TOOLS.some(([id]) => id === page) && !on.includes(page) ? "tools" : page;
    for (const a of document.querySelectorAll(".side a")) {
      const now = a.dataset.page === line ? "page" : "false";
      if (a.getAttribute("aria-current") !== now) a.setAttribute("aria-current", now);
    }
  }
  document.addEventListener("tools-state", (e) => tools(e.detail));
  document.addEventListener("page-shown", here);
  here();

  const soon = () => setTimeout(refresh, 250);
  for (const type of ["change", "click"]) document.addEventListener(type, soon);
  addEventListener("focus", refresh);
  setInterval(refresh, 3000);
  refresh();
}
