# Reference stills (0.1.24)

What "the same look as 0.1.24" is checked against once the web wallpaper engine is gone (0.2.0, WS10-2; the picture tests in WS10-4 compare the native renderer with these).

- `manifest.json`: one line per still: wallpaper, option, size, renderer asked for and the one that drew it, moment, `light` (mean of (r+g+b)/3 per pixel, 0-255) and `grid` (mean r, g, b of each of 32x18 boxes, 18x32 on portrait, row by row). The head says which commit, browser and graphics card made them.
- `small/`: 480 px WebP copies, to look at. Committed.
- `full/`: the full-size PNGs (about 190 MB). Not committed (`.gitignore`); make them again with the tool.

## What's in it

Every wallpaper in `src/wallpapers/catalog.js`, 263 stills:

- defaults: 1920x1080 at 40 s and 137 s, 1080x1920 at 40 s, all on the GPU renderer, plus 1920x1080 at 40 s on the CPU renderer;
- every other choice of every option (palettes, looks, views, boards, shapes, clock styles…), one at a time, the rest at their defaults: 1920x1080, 40 s, GPU. Hover-only options (`fx`, `scramble`) are left out: they don't show in a still.

Every still shows 10:08 on 2026-12-05 (local time) with `Math.random` seeded with 1, so the clock and anything random are the same every time. Checked: drawing the 100 defaults again gives identical pictures (light x1.0000, grid 0.00%).

Known gaps:

- Star trails and the black hole draw their stills on the canvas (CPU) even when the GPU is asked for: star trails has only one renderer, and the black hole's still mode uses its canvas version. Their "gpu" stills are the CPU picture.
- Still mode draws at device pixel ratio 1, the black hole on its canvas, and no reactions: the live stills below cover those. The overlay (corner clock, hover corners, now-playing card) is still missing: it is drawn by `wallpapers/host.html`, which needs the app (WS10-12).

## Making them again

1. `bun x vite --port 5174` (or the "vite-5174" launch config) in a checkout whose `src/wallpapers` matches 0.1.24 (`git diff v0.1.24 -- src wallpapers` is empty).
2. Open http://localhost:5174/tools/references.html in a visible browser window (hidden pages get no animation frames) and press "capture everything" (about 2 minutes on the owner's PC), or open it with `?run=all`.
3. "check repeatability" draws the defaults again and compares them with the manifest. "remake small copies" rebuilds `small/` from `full/`.

The frozen clock and seeded random come from the dev server (`vite.config.js`, `referencesTool`), not from the wallpapers: their code is as 0.1.24 shipped it.

## Live stills (WS10-12)

`live.json`, made by the tool's "capture live" button (`?run=live`), about 5 minutes. The wallpaper runs as in the app, not in still mode, on a clock the dev server makes virtual (`?__virtual`: animation frames, timers and `performance.now` move only when the tool says), so the pictures are the same every time even in a hidden window:

- every wallpaper at its defaults on a 2x screen (`?__dpr=2`): 1920x1080 CSS px, a 3840x2160 picture, after 3 s;
- the black hole and each of its options on its GPU renderer (its still mode uses the canvas one), after 3 s;
- reactions on eight wallpapers (jellyfish, big jellyfish, satin, radar, sakura, clock, silicon, black hole): nothing (7 s), a WhatsApp-green message at 4 s seen at 5 s, a red waiting app at 4 s seen at 7 s, a flash at 4 s seen at 4.1 s, and on the jellies 30 waiting at 4 s seen at 11 s.

Each entry has `dpr`, `elapsed` (seconds of the virtual clock) and `script` (each reaction with when it arrived, as signals.rs sends it). The scene time is `elapsed` plus the wallpaper's own start (40 s for most, 20 s for the sheens, shimmer, pond, cloud sea and night scenes): a live frame at 0 s is the still at 40. Every canvas in the page is laid into one picture, so DOM text (there is none in the wallpapers) wouldn't show.

Known: the constellation at 3 s shows only its stars (the cat draws itself in later), so its 2x still says little; the 2x stills of the clock, circuit and impossible differ most from their 1x stills (x1.2-1.5 light), as expected when characters keep their CSS size on a finer grid.

The picture tests don't compare them yet: that needs each wallpaper's start time on the native side, and the native runner to play the script on its own clock (`apps::Apps`), as the reaction tests do.

## Picture tests (WS10-4)

`bun run test:pictures` draws every still in `manifest.json` with the native renderer, headless, at the same size and moment, and checks it against the reference: total light within 3% and the 32x18 grid difference under 5% (`sum |a - b| / sum max(a, b)`, as `tools/references.js` compares). About 20 s on the owner's PC. Failures get the reference, the native picture and their difference side by side (top: pixels, when the full-size PNGs are there; bottom: the 32x18 boxes, always) in `native/target/pictures/index.html`, with `results.json` next to it.

- `-- --full <dir>` (or `AFTERGLOW_REFS_FULL`): where `full/` is, for pixel differences. In a worktree, point it at the main checkout's `test-references/full`.
- `-- --only <text>`: only the stills whose name has it.
- With no `--renderer`, both renderers draw (WS1-9). `-- --renderer cpu` draws only on WS1's native CPU renderer: every still whose wallpaper and options have a CPU version, against every reference including the web's canvas (`cpu`) ones, which the GPU path skips. A CPU still must also look as the GPU picture of the same still, within the same limits; where the GPU misses the reference too, looking as the GPU's is enough. Without a graphics card it is held to the reference only. About 20 s.
- `-- --known <file>`: stills known to fail, one name a line (`#` starts a note). They are reported as known and don't fail the run; a new failure does, and so does a known one that passes again (take it off the list). CI uses `known-gpu.txt` and `known-cpu.txt` here.

Test-only hooks (the app never uses them): the clock is frozen at the references' 10:08 on Saturday 5 December 2026 in Dubai (`clocktime::freeze`), and the big jelly gets the hue the web's still mode picks (`floor(at * 7.3)`), passed as `?hue`.

Known gaps of the comparison:

- Star trails and the black hole: their "gpu" references are the web's canvas pictures (see above). Both pass anyway.
- The clock wallpaper's glyphs are random: the web drew them with `Math.random` (seeded), native with its own dice, in `HashMap` order (so not even the same twice). Same digits, layout and colours; the boxes differ by 30-45%.
- Sakura's falling petals and some stars are random on both sides; very dark wallpapers (sakura, constellation) turn small differences into large shares.
