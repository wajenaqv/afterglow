# The web wallpapers (archive)

Reference only: nothing here is built, tested or shipped. Since 0.2.0 every
wallpaper, the corners over it and the edge strips are drawn natively
(`native/`, wgpu or the CPU), on Windows and macOS. This is the WebGL2 /
canvas 2D code that drew them in webviews up to 0.1.x, kept so a native
port can be checked against where it came from (owner, DEC-4, 2026-12-07:
archive, not delete). Moved here in WS8-1.

| here | was | what it is |
|---|---|---|
| `wallpapers/*.html` | `wallpapers/` | one page per wallpaper, `host.html` (the wallpaper window: a frame per monitor) and `edge.html` (an edge strip) |
| `src/wallpapers/*.js`, `wallpaper.css` | `src/wallpapers/` | the scenes and their two renderers (WebGL2 `*-gl.js`, canvas 2D), the shared parts (`common.js`, `waiting.js`, `gpu.js`, `glyph-atlas.js`, `oled.js`) and `host.js` |
| `tools/references.html`, `references.js` | `tools/` | made the 0.1.24 reference stills in `test-references/` (WS10-2) |
| `tools/chrome-ink.js` | `tools/` | measured Chrome's ink per glyph for `native/src/ink.rs` |
| `tools/edge-compare.js` | `tools/` | the edge strip's looks, web next to native (WS6-2) |
| `vite.config.js` | `vite.config.js` | the build as it was: every page above as an input, and the dev server's reference-still plugin (`?__now`, `?__seed`, `?__virtual`, `?__dpr`) |

What Settings still uses stayed in `src/wallpapers/`: `catalog.js`,
`palettes.js` and `clockcolours.js` (`bun run colours -- --check` makes
`native/src/wallcolours.rs` from them), `clockstyles.js` and
`clock-fonts.json`, `edgelight.js` (the edge page's preview), and
`hoverclock.js`, `nowplaying.js` and `hovercorners.js` (the corners page
draws its own corners over the clock wallpaper). The files here import
those with paths that no longer resolve from this folder.

## How it last ran

They ran for the last time from `rust-improvements` at `e07af16`
(2026-12-07), and in the 0.1.24 and 0.1.25 releases. To run them again,
check that commit out rather than wiring this folder back in:

```
git worktree add ../afterglow-web e07af16
cd ../afterglow-web
bun install
bun run dev
```

Then open `http://localhost:5173/wallpapers/jellyfish.html` (any page above;
`?render=gpu|cpu`, the wallpaper's options as query parameters, `?still=1&at=40`
for a still). In the app at that commit they were the wallpapers with
`AFTERGLOW_NATIVE=0` on Windows, and by default on macOS.
