import { defineConfig } from "vite";
import { writeFileSync, mkdirSync } from "node:fs";
import { execSync } from "node:child_process";
import { resolve } from "node:path";

// Dev-only: tools/record.html posts the finished README GIF here and it is
// written to assets/readme/. configureServer only runs under `vite` (dev),
// never in builds, and only files under assets/readme/ with a fixed name can
// be written.
const README_FILES = new Set(["jellyfish.gif"]);
function readmeArtSaver() {
  return {
    name: "readme-art-saver",
    configureServer(server) {
      server.middlewares.use("/__save-readme-art", (req, res) => {
        const name = new URL(req.url, "http://x").searchParams.get("name");
        if (req.method !== "POST" || !README_FILES.has(name)) {
          res.statusCode = 400;
          return res.end("bad request");
        }
        const chunks = [];
        req.on("data", (c) => chunks.push(c));
        req.on("end", () => {
          const buf = Buffer.concat(chunks);
          writeFileSync(resolve(import.meta.dirname, "assets/readme", name), buf);
          res.end(String(buf.length));
        });
      });
    },
  };
}

// Dev-only: tools/references.html (WS10-2) saves the 0.1.24 reference stills
// here. Only into test-references/ (full/ is git-ignored, small/ and
// manifest.json are committed), only names made of [a-z0-9._=-].
// It also makes stills repeatable without touching wallpaper code: a page
// opened with ?__now=<ms since 1970> gets a clock frozen at that moment plus
// the time since load, and ?__seed=<n> gets a seeded Math.random. Both are
// injected only by the dev server, never in builds.
const REF_DIRS = { full: "test-references/full", small: "test-references/small", root: "test-references" };
function referencesTool() {
  return {
    name: "references-tool",
    apply: "serve",
    transformIndexHtml(html) {
      const script = `<script>(() => {
  const p = new URLSearchParams(location.search);
  // ?__virtual: a clock that only moves when the page that made the frame
  // says so (WS10-12: live frames at a set moment, reactions at set times).
  // performance.now, animation frames and timers all follow it; the tool calls
  // __vclock.advance(ms), which runs what falls due one 60 Hz step at a time.
  if (p.has("__virtual")) {
    let vnow = 0, nextId = 1;
    const timers = new Map(), frames = new Map();
    performance.now = () => vnow;
    const addTimer = (fn, ms, args, every) => { const id = nextId++; timers.set(id, { fn, at: vnow + Math.max(0, +ms || 0), args, every }); return id; };
    window.setTimeout = (fn, ms, ...args) => addTimer(fn, ms, args, 0);
    window.setInterval = (fn, ms, ...args) => addTimer(fn, ms, args, Math.max(1, +ms || 0));
    window.clearTimeout = window.clearInterval = (id) => timers.delete(id);
    window.requestAnimationFrame = (fn) => { const id = nextId++; frames.set(id, fn); return id; };
    window.cancelAnimationFrame = (id) => frames.delete(id);
    Object.defineProperty(document, "hidden", { get: () => false });
    Object.defineProperty(document, "visibilityState", { get: () => "visible" });
    const call = (fn, args) => { try { typeof fn === "function" ? fn(...args) : 0; } catch (e) { console.error(e); } };
    window.__vclock = {
      now: () => vnow,
      advance(ms) {
        const end = vnow + ms;
        while (vnow < end) {
          vnow = Math.min(end, vnow + 1000 / 60);
          for (let k = 0; k < 1000; k++) {
            let due = null;
            for (const [id, t] of timers) if (t.at <= vnow && (!due || t.at < due[1].at)) due = [id, t];
            if (!due) break;
            const [id, t] = due;
            if (t.every) t.at += t.every; else timers.delete(id);
            call(t.fn, t.args || []);
          }
          const now = [...frames];
          frames.clear();
          for (const [, fn] of now) call(fn, [vnow]);
        }
      },
    };
  }
  // ?__dpr=2: the page thinks it is on a screen at that scale
  if (p.has("__dpr")) {
    const dpr = Number(p.get("__dpr")) || 1;
    Object.defineProperty(window, "devicePixelRatio", { get: () => dpr });
  }
  if (p.has("__now")) {
    const fixed = Number(p.get("__now")), t0 = performance.now(), RealDate = Date;
    const now = () => fixed + (performance.now() - t0);
    class FrozenDate extends RealDate {
      constructor(...a) { if (a.length) super(...a); else super(now()); }
      static now() { return now(); }
    }
    window.Date = FrozenDate;
  }
  if (p.has("__seed")) {
    let s = (Number(p.get("__seed")) >>> 0) || 1;
    Math.random = () => { s = (s + 0x6D2B79F5) >>> 0; let t = s; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
  }
})();</script>`;
      return html.replace(/<head>/i, "<head>" + script);
    },
    configureServer(server) {
      server.middlewares.use("/__reference-info", (req, res) => {
        let commit = "unknown";
        try { commit = execSync("git rev-parse HEAD", { cwd: import.meta.dirname }).toString().trim(); } catch {}
        res.setHeader("content-type", "application/json");
        res.end(JSON.stringify({ commit }));
      });
      server.middlewares.use("/__save-reference", (req, res) => {
        const q = new URL(req.url, "http://x").searchParams;
        const dir = REF_DIRS[q.get("dir")], name = q.get("name") || "";
        if (req.method !== "POST" || !dir || !/^[a-z0-9][a-z0-9._=-]*\.(png|webp|json)$/.test(name) || name.includes("..")) {
          res.statusCode = 400;
          return res.end("bad request");
        }
        const chunks = [];
        req.on("data", (c) => chunks.push(c));
        req.on("end", () => {
          const buf = Buffer.concat(chunks);
          const folder = resolve(import.meta.dirname, dir);
          mkdirSync(folder, { recursive: true });
          writeFileSync(resolve(folder, name), buf);
          res.end(String(buf.length));
        });
      });
    },
  };
}

// Tauri loads the dev server in dev and the built `dist/` in release.
export default defineConfig({
  clearScreen: false,
  // a new id each build: the wallpaper cards' kept stills are made again (src/stills.js)
  define: { __BUILD_ID__: JSON.stringify(String(Date.now())) },
  plugins: [readmeArtSaver(), referencesTool()],
  server: {
    port: 5173,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: {
    target: "es2022",
    outDir: "dist",
    rollupOptions: {
      input: {
        main: resolve(import.meta.dirname, "index.html"),
        host: resolve(import.meta.dirname, "wallpapers/host.html"),
        edge: resolve(import.meta.dirname, "wallpapers/edge.html"),
        jellyfish: resolve(import.meta.dirname, "wallpapers/jellyfish.html"),
        "big-jellyfish": resolve(import.meta.dirname, "wallpapers/big-jellyfish.html"),
        paws: resolve(import.meta.dirname, "wallpapers/paws.html"),
        clock: resolve(import.meta.dirname, "wallpapers/clock.html"),
        cloudsea: resolve(import.meta.dirname, "wallpapers/cloudsea.html"),
        shimmer: resolve(import.meta.dirname, "wallpapers/shimmer.html"),
        pond: resolve(import.meta.dirname, "wallpapers/pond.html"),
        marble: resolve(import.meta.dirname, "wallpapers/marble.html"),
        satin: resolve(import.meta.dirname, "wallpapers/satin.html"),
        sakura: resolve(import.meta.dirname, "wallpapers/sakura.html"),
        constellation: resolve(import.meta.dirname, "wallpapers/constellation.html"),
        currents: resolve(import.meta.dirname, "wallpapers/currents.html"),
        magnet: resolve(import.meta.dirname, "wallpapers/magnet.html"),
        attractor: resolve(import.meta.dirname, "wallpapers/attractor.html"),
        silk: resolve(import.meta.dirname, "wallpapers/silk.html"),
        drape: resolve(import.meta.dirname, "wallpapers/drape.html"),
        startrails: resolve(import.meta.dirname, "wallpapers/startrails.html"),
        blackhole: resolve(import.meta.dirname, "wallpapers/blackhole.html"),
        planet: resolve(import.meta.dirname, "wallpapers/planet.html"),
        radar: resolve(import.meta.dirname, "wallpapers/radar.html"),
        circuit: resolve(import.meta.dirname, "wallpapers/circuit.html"),
        silicon: resolve(import.meta.dirname, "wallpapers/silicon.html"),
        "silicon-processor": resolve(import.meta.dirname, "wallpapers/silicon-processor.html"),
        "silicon-dark": resolve(import.meta.dirname, "wallpapers/silicon-dark.html"),
        impossible: resolve(import.meta.dirname, "wallpapers/impossible.html"),
      },
    },
  },
});
