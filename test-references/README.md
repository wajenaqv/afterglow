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
- No stills at 2x (still mode draws at device pixel ratio 1), and none of the overlay (corner clock, hover corners, now-playing card) or of reactions. See WS10-12 on the board.

## Making them again

1. `bun x vite --port 5174` (or the "vite-5174" launch config) in a checkout whose `src/wallpapers` matches 0.1.24 (`git diff v0.1.24 -- src wallpapers` is empty).
2. Open http://localhost:5174/tools/references.html in a visible browser window (hidden pages get no animation frames) and press "capture everything" (about 2 minutes on the owner's PC), or open it with `?run=all`.
3. "check repeatability" draws the defaults again and compares them with the manifest. "remake small copies" rebuilds `small/` from `full/`.

The frozen clock and seeded random come from the dev server (`vite.config.js`, `referencesTool`), not from the wallpapers: their code is as 0.1.24 shipped it.
