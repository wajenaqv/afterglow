// Settings smoke test: opens the Settings window's page in a headless
// Chrome or Edge, against the browser stand-in (no app needed), and fails if
//   - any page throws a script error or logs one,
//   - a page doesn't show when its link is followed,
//   - a choice (a `.seg` button, a checkbox) doesn't take when clicked,
//   - a choice isn't still there after reloading (it was saved and loaded).
// Run: bun run test:settings. The browser: CHROME_PATH, else Chrome or Edge
// where they're usually installed.

import { existsSync } from "node:fs";
import { createServer } from "vite";
import puppeteer from "puppeteer-core";

const TOOLS = ["align", "awake", "find", "focus", "icons", "monitors", "tests", "sound"];
const PAGES = ["wallpaper", "screensaver", "corners", "edge", "apps", "agents", "jobs", "tools", ...TOOLS, "activity", "performance", "general", "welcome"];

function findBrowser() {
  const candidates = [
    process.env.CHROME_PATH,
    "C:/Program Files/Google/Chrome/Application/chrome.exe",
    "C:/Program Files (x86)/Google/Chrome/Application/chrome.exe",
    "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
    "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
  ];
  const found = candidates.find((p) => p && existsSync(p));
  if (!found) throw new Error("no Chrome or Edge found: set CHROME_PATH");
  return found;
}

/** Disabled, or under something switched off (pointer-events: none) */
const locked = (x) => x.disabled || getComputedStyle(x).pointerEvents === "none";

/** Settings → screensaver: every choice of every moment and of both pickers */
async function screensaver(page, settle) {
  const here = "screensaver";
  const prefs = () => page.evaluate(() => JSON.parse(localStorage.getItem("afterglow:settings") ?? "{}").screensaver ?? {});
  await page.click("#ss-act");
  if ((await page.$eval("#ss-act", (x) => x.getAttribute("aria-checked"))) !== "true") fail(`${here}: the switch didn't take`);
  // the page draws its choices again after each click: find each one anew
  const every = async (where, sel) => {
    const what = await page.$$eval(sel, (all) => all.filter((x) => x.offsetParent).map((x) => Object.entries(x.dataset).filter(([k]) => k !== "cmd").map(([k, v]) => `[data-${k.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`)}="${v}"]`).join("")));
    if (!what.length) fail(`${here}: nothing to choose in ${where}`);
    for (const key of what) {
      const b = await page.$(`#page-screensaver button${key}`);
      if (!b) continue; // it belonged to another choice (fill, when a colour of your own is picked)
      await b.evaluate((x) => x.click());
      await settle(15);
      if ((await page.$eval(`#page-screensaver button${key}`, (x) => x.getAttribute("aria-pressed")).catch(() => "gone")) !== "true") fail(`${here}: ${where} ${key} didn't take when clicked`);
    }
  };
  for (const at of ["away", "saver", "off", "back"]) {
    await page.click(`#sv [data-at="${at}"]`);
    await every(at, "#sv-choices .seg button");
    for (const name of at === "saver" ? ["lights", "names", "oled"] : []) {
      for (let i = 0; i < 2; i++) {
        const was = await page.$eval(`#sv [name="${name}"]`, (x) => x.checked);
        await page.click(`#sv [name="${name}"]`);
        await settle(50);
        if ((await page.$eval(`#sv [name="${name}"]`, (x) => x.checked)) === was) fail(`${here}: the ${name} checkbox didn't change`);
      }
    }
  }
  // a Mac that turns its screen off first: said only when it matters
  {
    const said = await page.evaluate(async () => {
      const { neverSeen, locksSooner } = await import("/src/screensaverpage.js");
      const p = { after: 5, lock: true, lock_after: 5, then: "sleep" };
      return {
        battery: neverSeen(p, [2, 10])?.join(" "),
        both: neverSeen({ ...p, after: 10 }, [2, 10])?.join(" "),
        neither: neverSeen({ ...p, after: 1 }, [2, 10]) ?? neverSeen(p, [null, null]),
        lock: locksSooner(p, [null, 9]),
        fine: locksSooner(p, [null, 10]) + locksSooner({ ...p, lock_after: 0 }, [2, 2]) + locksSooner({ ...p, lock: false }, [2, 2]) + locksSooner({ ...p, then: "keep" }, [null, 9]),
      };
    });
    if (!said.battery?.startsWith("You won't see it on battery.") || !said.both?.includes("2 min on battery and 10 min on power") || !said.lock.includes("9 min on power") || said.neither || said.fine) fail(`${here}: the screen going off first: ${JSON.stringify(said)}`);
  }
  // Windows' power plan the same, in its own words
  {
    const said = await page.evaluate(async () => {
      const { neverSeen } = await import("/src/screensaverpage.js");
      const p = { after: 10, lock: true, lock_after: 15, then: "sleep" };
      return { desk: neverSeen(p, [null, 10], false)?.join(" "), laptop: neverSeen(p, [5, 15], false)?.join(" "), later: neverSeen(p, [null, 15], false) };
    });
    if (said.desk !== "You won't see it. Windows turns the screen off after 10 min plugged in, and the screensaver starts after 10 min." || !said.laptop?.startsWith("You won't see it on battery. Windows turns the screen off after 5 min on battery") || said.later) fail(`${here}: Windows turning the screen off first: ${JSON.stringify(said)}`);
  }
  // OLED care on and the screens never off: the screens-off moment says so
  {
    await page.click('#sv [data-at="saver"]');
    if (!(await page.$eval('#sv [name="oled"]', (x) => x.checked))) await page.click('#sv [name="oled"]');
    await page.click('#sv [data-at="off"]');
    await page.click('#sv [data-set="off"][data-v="0"]');
    await settle(50);
    if (!(await page.$eval("#sv-choices", (x) => x.textContent.includes("best care")))) fail("screensaver: OLED care on and the screens never off, but no note says off is the best care");
    await page.click('#sv [data-set="off"][data-v="30"]');
    await page.click('#sv [data-at="saver"]');
    await page.click('#sv [name="oled"]');
  }
  // the clock: every style, and every option
  await page.click('#sv [data-at="saver"]');
  await page.click('#sv [data-pick="clock"]');
  await every("the clocks", ".sv-tile[data-clock]");
  await every("the clock's options", "#sv-own .sv-pills button");
  await page.click('#sv-own [data-pick=""]');
  // the wallpapers: one, then every option of each; then taking turns
  await page.click('#sv [data-pick="wall"]');
  await page.click('#sv [data-set="show"][data-v="one"]');
  const walls = await page.$$eval("#sv .sv-tile[data-wall]", (all) => all.map((x) => x.dataset.wall));
  if (walls.length < 30) fail(`${here}: only ${walls.length} wallpapers to pick from`);
  for (const id of walls) {
    await page.$eval(`#sv .sv-tile[data-wall="${id}"]`, (x) => x.click());
    if ((await prefs()).wallpaper !== id) fail(`${here}: ${id} wasn't picked`);
    if (await page.$("#sv-own .sv-pills button")) await every(id, "#sv-own .sv-pills button");
  }
  await page.click('#sv [data-set="show"][data-v="turns"]');
  const before = (await prefs()).turns.length;
  await page.$eval('#sv .sv-tick[aria-pressed="false"]', (x) => x.click());
  if ((await prefs()).turns.length !== before + 1) fail(`${here}: a wallpaper wasn't added to the turns`);
  await every("taking turns", '#sv-choices [data-set="turn_minutes"]');
  await page.keyboard.press("Escape");
  // the clock moves with the arrow keys, and swaps with what's in its corner
  await page.focus("#sv-names");
  await page.keyboard.press("ArrowRight");
  const p = await prefs();
  await page.focus("#sv-clock");
  for (const key of ["Home", "ArrowUp", "ArrowLeft"]) await page.keyboard.press(key);
  const q = await prefs();
  if (p.list_at === q.clock_at && q.list_at === q.clock_at) fail(`${here}: the clock and the names are both in ${q.clock_at}`);
  if (q.clock_at !== "top-left") fail(`${here}: the arrow keys left the clock at ${q.clock_at}`);
}

/** Settings → tools: the list, the sidebar's lines, a tool's switch, its keys and choices, and the panel */
async function tools(page, settle, url) {
  const at = (hash) => page.evaluate((h) => (location.hash = h), hash).then(() => settle(400));
  const side = () => page.$$eval("#side-tool-list a", (all) => all.map((a) => a.dataset.page + (a.getAttribute("aria-current") === "page" ? "*" : "")).join(" "));
  const saved = () => page.evaluate(() => JSON.parse(localStorage.getItem("afterglow:settings") ?? "{}").tools ?? {});
  const want = (what, got, wanted) => String(got) === String(wanted) || fail(`tools: ${what}: ${got}, not ${wanted}`);
  // (every page's boxes were clicked twice over above: start from a new install)
  await page.evaluate(() => {
    const s = JSON.parse(localStorage.getItem("afterglow:settings"));
    delete s.tools;
    localStorage.setItem("afterglow:settings", JSON.stringify(s));
  });
  await at("tools");
  await settle(1300);
  want("a new install's lines", await side(), "find focus tools*");
  // a tool that's off: greyed, its choices can't be clicked, "+ more tools" is lit
  await at("sound");
  want("an off tool's page", await page.$eval("#page-sound .t-body", (x) => x.inert), true);
  want("the line lit for an off tool", await side(), "find focus tools*");
  if (!(await page.$eval("#page-sound .t-touches", (x) => x.textContent)).includes("Changes your PC")) fail("tools: sound doesn't say it changes the PC");
  await page.click("#page-sound .t-switch");
  await settle(300);
  want("the lines with sound on", await side(), "find focus sound* tools");
  want("sound's page once on", await page.$eval("#page-sound .t-body", (x) => x.inert), false);
  // an output's name, a rule, and hiding one from the lists
  await page.$eval('[data-out="phones"]', (x) => ((x.value = "cans"), x.dispatchEvent(new Event("change", { bubbles: true }))));
  await page.click('[data-add="Spotify.exe"]');
  await settle(200);
  await page.click('[data-rule="1"][data-step="1"]');
  await page.click('[data-shown="tv"]');
  await settle(300);
  const sound = (await saved()).sound;
  want("the output's name", sound.outs[0].name, "cans");
  want("the rules", sound.rules.map((r) => `${r.app}:${r.out}`).join(), "Overwatch.exe:phones,Spotify.exe:desk");
  want("the hidden output", sound.outs[2].hidden, true);
  // keys: Shift alone won't do, Ctrl+Alt+J is taken in
  await page.click('#page-sound [data-keys="key"]');
  await page.keyboard.down("Shift");
  await page.keyboard.press("KeyJ");
  await page.keyboard.up("Shift");
  want("a key without Ctrl or Alt", (await saved()).sound.key, "Ctrl+Alt+KeyS");
  await page.keyboard.down("Control");
  await page.keyboard.down("Alt");
  await page.keyboard.press("KeyJ");
  await page.keyboard.up("Alt");
  await page.keyboard.up("Control");
  await settle(200);
  want("the recorded keys", (await saved()).sound.key, "Ctrl+Alt+KeyJ");
  // monitors: switching input asks first
  await at("monitors");
  await page.click("#page-monitors .t-switch");
  await settle(300);
  await page.click('[data-more="a"]');
  await page.click('[data-input="a"][data-step="1"]');
  await settle(100);
  if (!(await page.$("[data-switch]"))) fail("tools: switching a monitor's input didn't ask first");
  await page.click("[data-cancel]");
  await settle(1200);
  if (await page.$("[data-switch]")) fail("tools: cancel left the question there");
  // a focus round shows its time on the left and in the status bar
  await at("focus");
  await page.click('#page-focus [data-do="start"]');
  await settle(1300);
  if (!/^focus \d\d:\d\d/.test(await page.$eval("#status .st-tools", (x) => x.textContent))) fail("tools: no focus time in the status bar");
  want("focus's word is green", await page.$eval('#side-tool-list [data-page="focus"] i', (x) => x.className), "on");
  await page.click('#page-focus [data-do="stop"]');

  // the panel: rows for what's on, a typed line, an off tool, Esc
  await page.goto(`${url}panel.html`, { waitUntil: "load" });
  await settle(700);
  const rows = () => page.$$eval("#rows .row > span", (all) => all.map((x) => x.textContent).filter(Boolean).join(" "));
  want("the panel's rows", await rows(), "focus timer monitors sound colour");
  await page.keyboard.type("timer 4 tea"); // the line has the focus
  await settle(200);
  await page.keyboard.press("Enter");
  await settle(300);
  want("the panel's timer", (await page.$eval("#rows", (x) => x.textContent)).includes("tea 0"), true);
  await page.keyboard.type("test");
  await settle(200);
  if (!(await page.$eval("#rows", (x) => x.textContent)).includes("that tool is off")) fail("tools: the panel doesn't say a typed tool is off");
  await page.keyboard.press("Escape");
  await settle(200);
  want("Esc empties the line", await page.$eval("#cmd", (x) => x.value), "");
  await page.goto(url, { waitUntil: "load" });
  await settle(600);
}

const failures = [];
const fail = (what) => {
  failures.push(what);
  console.log(`  FAIL ${what}`);
};

// only the Settings page itself (docs/ideas holds mocks with their own imports)
const server = await createServer({ server: { port: 0, strictPort: false }, logLevel: "error", optimizeDeps: { entries: ["index.html", "panel.html"] } });
await server.listen();
const url = server.resolvedUrls.local[0];
const browser = await puppeteer.launch({ executablePath: findBrowser(), headless: true, args: ["--no-first-run", "--mute-audio"] });

try {
  const page = await browser.newPage();
  await page.setViewport({ width: 1100, height: 800 });
  let errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => {
    // a failed load is reported below with its address
    if (m.type() === "error" && !m.text().startsWith("Failed to load resource")) errors.push(m.text());
  });
  page.on("response", (r) => {
    // the browser asks for a tab icon by itself; the app never does
    if (r.status() >= 400 && !r.url().endsWith("/favicon.ico")) errors.push(`${r.status()} for ${r.url().replace(url, "/")}`);
  });
  const takeErrors = (where) => {
    for (const e of errors) fail(`${where}: script error: ${e}`);
    errors = [];
  };
  const settle = (ms = 400) => new Promise((r) => setTimeout(r, ms));

  // a fresh stand-in each run
  await page.goto(url, { waitUntil: "load" });
  await page.evaluate(() => localStorage.clear());
  await page.reload({ waitUntil: "load" });
  await settle(800);
  takeErrors("start");

  for (const name of PAGES) {
    console.log(`page ${name}`);
    await page.evaluate((n) => (location.hash = n), name);
    await settle();
    const shown = await page.evaluate((n) => {
      const s = document.querySelector(`#page-${n}`);
      return !!s && !s.hidden && s.getClientRects().length > 0;
    }, name);
    if (!shown) fail(`${name}: the page didn't show`);
    takeErrors(name);
    if (name === "welcome") continue; // its buttons move between steps
    // edge's choices wait until it's on
    if (name === "edge" && (await page.$eval("#edge-act", (x) => x.getAttribute("aria-checked"))) !== "true") {
      await page.click("#edge-act");
      await settle(200);
    }

    // a tool's choices wait until it's on
    if (TOOLS.includes(name) && (await page.$eval(`#page-${name} .t-switch`, (x) => x.getAttribute("aria-checked"))) !== "true") {
      await page.click(`#page-${name} .t-switch`);
      await settle(200);
    }

    // the screensaver shows one moment's choices at a time
    if (name === "screensaver") {
      await screensaver(page, settle);
      takeErrors(`${name} (clicking)`);
      continue;
    }

    // every choice on the page: click each option, it must show as picked
    const segs = await page.$$(`#page-${name} .seg`);
    for (const [i, seg] of segs.entries()) {
      if (!(await seg.isVisible())) continue;
      const buttons = await seg.$$("button[aria-pressed]");
      for (const b of buttons) {
        if (!(await b.isVisible()) || (await b.evaluate(locked))) continue;
        const label = (await b.evaluate((x) => x.textContent.trim())) || "?";
        await b.click();
        // some ask the app and show what it says, a moment later
        const pressed = await b.waitForSelector("xpath/self::*[@aria-pressed='true']", { timeout: 1000 }).then(() => "true", () => "false");
        if (pressed !== "true") fail(`${name}: choice ${i + 1} "${label}" didn't take when clicked`);
      }
    }
    const boxes = await page.$$(`#page-${name} input[type=checkbox]`);
    for (const box of boxes) {
      if (!(await box.isVisible()) || (await box.evaluate(locked))) continue;
      const before = await box.evaluate((x) => x.checked);
      await box.click();
      await settle(150);
      if ((await box.evaluate((x) => x.checked)) === before) fail(`${name}: a checkbox (${await box.evaluate((x) => x.id || x.name || x.closest("label")?.textContent.trim().slice(0, 40))}) didn't change when clicked`);
    }
    takeErrors(`${name} (clicking)`);
  }

  console.log("tools");
  await tools(page, settle, url);
  takeErrors("tools");

  // "< value >" pickers keep their width whatever is chosen, so the arrows stay under the mouse
  console.log("pickers");
  await page.evaluate(() => (location.hash = "wallpaper"));
  await settle();
  const ids = await page.evaluate(async () => (await import("/src/wallpapers/catalog.js")).WALLPAPERS.map((w) => w.id));
  let pickers = 0;
  for (const id of ids) {
    await page.evaluate((id) => (location.hash = `wallpaper/${id}`), id);
    await settle(150);
    const seen = await page.evaluate(() =>
      [...document.querySelectorAll(".wall-detail .cyc")].filter((c) => c.offsetParent).map((c) => {
        const next = c.querySelector(".cyc-b:last-child"), sel = c.querySelector("select"), was = sel.selectedIndex;
        const at = [...sel.options].map((_, i) => ((sel.selectedIndex = i), Math.round(next.getBoundingClientRect().left)));
        sel.selectedIndex = was;
        const box = c.getBoundingClientRect();
        return { at: [...new Set(at)], width: Math.round(box.width), out: box.right > innerWidth };
      }),
    );
    pickers += seen.length;
    if (seen.some((p) => p.at.length > 1)) fail(`${id}: a picker's arrow moves with its value`);
    if (seen.some((p) => p.out)) fail(`${id}: a picker runs off the window`);
  }
  if (!pickers) fail("pickers: found none on the wallpapers' pages");
  takeErrors("pickers");

  // what was picked must come back after a reload (saved, then loaded)
  console.log("reload");
  await page.evaluate(() => (location.hash = "general"));
  await settle();
  const pick = await page.$("#syswall button[data-v=black]");
  if (pick) await pick.click();
  await settle(300);
  await page.reload({ waitUntil: "load" });
  await settle(800);
  takeErrors("reload");
  const kept = await page.evaluate(() => document.querySelector("#syswall button[data-v=black]")?.getAttribute("aria-pressed"));
  if (kept !== "true") fail(`general: the system wallpaper choice wasn't there after a reload`);

  // problem reports: the two sample reports show word for word, "never ask"
  // is kept, and discard leaves nothing (the tray line opens #reports)
  console.log("reports");
  await page.evaluate(() => (location.hash = "reports"));
  await settle(400);
  await page.click("#rp-ask button[data-v=ask]"); // (the clicking above may have left it on never)
  await settle(200);
  const reports = () => page.evaluate(() => ({ hash: location.hash, title: document.querySelector("#rp-title").textContent, texts: [...document.querySelectorAll("#rp-items .rp-text")].map((p) => p.textContent), acts: !document.querySelector("#rp-acts").hidden, box: !document.querySelector("#rp-box").hidden, ask: document.querySelector("#rp-ask button[aria-pressed=true]")?.dataset.v }));
  let r = await reports();
  if (r.hash !== "#general") fail(`reports: #reports should open general, got ${r.hash}`);
  if (r.title !== "2 reports waiting" || !r.acts || !r.box) fail(`reports: two waiting reports should show with send and discard, got "${r.title}"`);
  const whole = r.texts.every((t) => { try { return Object.keys(JSON.parse(t)).join() === "version,os,os_version,kind,place,thread,message,wallpaper,renderer,gpu,monitors,times"; } catch { return false; } });
  if (r.texts.length !== 2 || !whole) fail("reports: each report should be shown whole, as the JSON that would be sent");
  await page.click("#rp-ask button[data-v=never]");
  await settle(200);
  r = await reports();
  if (r.ask !== "never" || r.title !== "2 reports kept, not asking") fail(`reports: never ask should say so, got "${r.title}"`);
  await page.click("#rp-discard");
  await settle(300);
  r = await reports();
  if (r.title !== "not asking" || r.acts || r.box) fail(`reports: after discard nothing should be left, got "${r.title}"`);
  await page.reload({ waitUntil: "load" });
  await settle(800);
  if ((await reports()).ask !== "never") fail("reports: never ask wasn't there after a reload");
  await page.click("#rp-ask button[data-v=ask]");
  await settle(200);
  takeErrors("reports");
} finally {
  await browser.close();
  await server.close();
}

if (failures.length) {
  console.log(`\n${failures.length} problem(s) in Settings`);
  process.exit(1);
}
console.log("\nSettings: every page shows, every choice takes, no script errors");
