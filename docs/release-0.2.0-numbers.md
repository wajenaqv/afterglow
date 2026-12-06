# 0.2.0 against 0.1.24: memory and CPU per wallpaper

For the 0.2.0 release notes (WS9-3). Not published: the owner picks what goes
into the notes.

Measured 2026-12-06 on the owner's PC: two monitors, NVIDIA GeForce RTX 5070
and AMD Radeon graphics, 30 fps. Each wallpaper was drawn for 15 s, then
measured for 20 s. The commands were:

```powershell
scripts\windows\perf-suite.ps1 -Exe <0.1.24 afterglow.exe> -Paths web -Settle 15 -Seconds 20 -Wallpapers <all 25>
scripts\windows\perf-suite.ps1 -Exe <0.2.0 afterglow.exe> -Paths gpu,cpu -Settle 15 -Seconds 20 -Wallpapers <all 25>
scripts\windows\perf-table.ps1 -Old perf\0.1.24-release.csv -New perf\0.2.0-release.csv
```

Both builds were release test copies (0.2.0 at 1aed44a). The CSVs are in
`perf\` on that PC and are not in git.

## The table

Each cell is private memory, then CPU. Private memory is for the app and
every process under it: in 0.1.24 that includes six WebView2 processes. CPU
is the share of one core: 100% is one core fully busy.

- **0.1.24 web**: 0.1.24's web wallpapers on the graphics card (Rendering: automatic).
- **0.2.0 GPU**: the native wallpapers on the graphics card. This is the default.
- **0.2.0 CPU**: Rendering set to CPU. A "(web)" cell is a wallpaper with no
  CPU version yet: 0.2.0 draws it as a web wallpaper on the CPU. Those cells
  are left out of that column's average.

| wallpaper | 0.1.24 web | 0.2.0 GPU | 0.2.0 CPU |
|---|---|---|---|
| jellyfish | 314 MB / 9.7% | 180 MB / 4.0% | 392 MB / 159.5% (web) |
| big-jellyfish | 314 MB / 9.8% | 197 MB / 4.6% | 426 MB / 82.5% (web) |
| clock | 367 MB / 17.9% | 203 MB / 4.6% | 59 MB / 32.5% |
| shimmer | 317 MB / 11.5% | 204 MB / 7.1% | 64 MB / 94.2% |
| pond | 318 MB / 7.0% | 204 MB / 3.3% | 64 MB / 81.4% |
| silk | 324 MB / 9.6% | 205 MB / 0.6% | 390 MB / 71.1% (web) |
| drape | 327 MB / 8.5% | 205 MB / 0.8% | 418 MB / 72.6% (web) |
| marble | 480 MB / 12.4% | 210 MB / 0.5% | 68 MB / 74.0% |
| satin | 333 MB / 7.8% | 204 MB / 2.0% | 69 MB / 63.3% |
| planet | 352 MB / 21.4% | 209 MB / 1.1% | 66 MB / 49.6% |
| currents | 363 MB / 14.9% | 213 MB / 20.7% | 71 MB / 39.4% |
| magnet | 385 MB / 14.0% | 211 MB / 13.7% | 71 MB / 36.5% |
| paws | 333 MB / 6.7% | 206 MB / 2.6% | 377 MB / 44.8% (web) |
| sakura | 354 MB / 24.7% | 210 MB / 10.5% | 65 MB / 27.0% |
| constellation | 358 MB / 6.4% | 206 MB / 2.9% | 63 MB / 19.2% |
| silicon | 349 MB / 19.1% | 212 MB / 7.2% | 71 MB / 41.9% |
| silicon-processor | 347 MB / 16.9% | 211 MB / 6.7% | 71 MB / 42.6% |
| silicon-dark | 352 MB / 22.3% | 212 MB / 7.5% | 72 MB / 45.6% |
| circuit | 375 MB / 7.4% | 206 MB / 2.5% | 65 MB / 31.0% |
| attractor | 349 MB / 10.3% | 207 MB / 6.6% | 374 MB / 39.7% (web) |
| impossible | 349 MB / 12.5% | 211 MB / 7.1% | 68 MB / 25.9% |
| radar | 352 MB / 13.4% | 205 MB / 7.1% | 63 MB / 25.0% |
| cloudsea | 346 MB / 8.0% | 207 MB / 4.1% | 68 MB / 55.6% |
| startrails | 411 MB / 18.8% | 205 MB / 7.2% | 89 MB / 55.1% |
| blackhole | 513 MB / 8.6% | 363 MB / 0.4% | 890 MB / 76.5% (web) |
| **average** | 359 MB / 12.8% | 212 MB / 5.4% | 68 MB / 46.7% |

Graphics memory (MB, dedicated + shared), average: web 209, gpu 175, cpu 0

RAM in use (working set), averaged over every wallpaper: 456 MB in 0.1.24,
152 MB in 0.2.0 on the GPU, and 211 MB in 0.2.0 on the CPU (that average
includes the web fallbacks).

## For the notes, in short

- **Memory:** on the default (GPU) path, 0.2.0 uses about 40% less private
  memory than 0.1.24 (212 MB against 359 MB on average) and a third of the
  RAM (152 MB against 456 MB). That's one process instead of seven. Every
  wallpaper is lower, the black hole included (363 MB against 513 MB).
- **CPU:** on the GPU path, 0.2.0 uses less than half the CPU on average
  (5.4% of a core against 12.8%). Silk, drape and marble are down to under
  1%; sakura and the silicon wallpapers are down to about a third. The one
  exception is currents, which goes from 14.9% to 20.7%.
- **Graphics memory:** 175 MB against 209 MB on average.
- **Rendering: CPU** is the light-memory choice, about 68 MB for wallpapers
  with a CPU version. But it costs CPU: 20–95% of a core at 30 fps across two
  monitors, and 47% on average. It suits PCs whose graphics card is the
  problem, not slow PCs. Jellyfish, big jellyfish, silk, drape, paws,
  attractor and the black hole have no CPU version yet. They fall back to web
  wallpapers drawn on the CPU, at 40–160% of a core and 370–890 MB.

## Things to know before quoting these numbers

- On the GPU path, private memory and graphics memory overlap: the graphics
  driver's shared memory is counted in both. Don't add the two together.
- The black hole on the GPU path measured 0.4% CPU with 10.7% graphics load,
  so its work is on the graphics card. Its 363 MB likely comes from the fresh
  graphics device it opens (WS7-5); this wasn't broken down.
- In the 0.1.24 run, each wallpaper was measured after switching from the one
  before it in the same process, in the order shown. Memory left over from
  earlier wallpapers can make the later rows look higher. The 0.2.0 runs used
  the same order, so the comparison is fair.
- `perf-suite.ps1` flags any rise over 10% against 0.1.24. On the GPU path,
  only graphics load (0.6% rising to 3–11%) and currents' CPU were flagged.
  On the CPU path, CPU rose for every wallpaper, as expected.
- This is one PC. A PC with only integrated graphics may differ, especially
  on the GPU path.
