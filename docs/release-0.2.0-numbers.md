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

Both builds were release test copies. The GPU column is from 1aed44a. The CPU
column was measured again on fb23361, after WS1 round 3 gave every wallpaper
a CPU version (`-Paths cpu`, perf\0.2.0-cpu-round3.csv). The CSVs are in
`perf\` on that PC and are not in git.

## The table

Each cell is private memory, then CPU. Private memory is for the app and
every process under it: in 0.1.24 that includes six WebView2 processes. CPU
is the share of one core: 100% is one core fully busy.

- **0.1.24 web**: 0.1.24's web wallpapers on the graphics card (Rendering: automatic).
- **0.2.0 GPU**: the native wallpapers on the graphics card. This is the default.
- **0.2.0 CPU**: Rendering set to CPU. Every wallpaper has a native CPU
  version. Some run slower on the CPU on purpose (DEC-2): the attractor, silk,
  drape, satin, marble, shimmer, pond and cloud sea at 6 fps, the planet at
  10 fps, and the black hole's trails and sweep at 10 fps without glow.

| wallpaper | 0.1.24 web | 0.2.0 GPU | 0.2.0 CPU |
|---|---|---|---|
| jellyfish | 314 MB / 9.7% | 180 MB / 4.0% | 55 MB / 18.0% |
| big-jellyfish | 314 MB / 9.8% | 197 MB / 4.6% | 55 MB / 11.6% |
| clock | 367 MB / 17.9% | 203 MB / 4.6% | 53 MB / 60.5% |
| shimmer | 317 MB / 11.5% | 204 MB / 7.1% | 61 MB / 50.0% |
| pond | 318 MB / 7.0% | 204 MB / 3.3% | 61 MB / 46.6% |
| silk | 324 MB / 9.6% | 205 MB / 0.6% | 65 MB / 46.3% |
| drape | 327 MB / 8.5% | 205 MB / 0.8% | 65 MB / 55.2% |
| marble | 480 MB / 12.4% | 210 MB / 0.5% | 61 MB / 34.5% |
| satin | 333 MB / 7.8% | 204 MB / 2.0% | 62 MB / 32.2% |
| planet | 352 MB / 21.4% | 209 MB / 1.1% | 62 MB / 35.3% |
| currents | 363 MB / 14.9% | 213 MB / 20.7% | 65 MB / 27.9% |
| magnet | 385 MB / 14.0% | 211 MB / 13.7% | 65 MB / 21.3% |
| paws | 333 MB / 6.7% | 206 MB / 2.6% | 58 MB / 8.0% |
| sakura | 354 MB / 24.7% | 210 MB / 10.5% | 60 MB / 11.2% |
| constellation | 358 MB / 6.4% | 206 MB / 2.9% | 57 MB / 8.4% |
| silicon | 349 MB / 19.1% | 212 MB / 7.2% | 64 MB / 28.3% |
| silicon-processor | 347 MB / 16.9% | 211 MB / 6.7% | 67 MB / 28.5% |
| silicon-dark | 352 MB / 22.3% | 212 MB / 7.5% | 67 MB / 30.8% |
| circuit | 375 MB / 7.4% | 206 MB / 2.5% | 59 MB / 15.5% |
| attractor | 349 MB / 10.3% | 207 MB / 6.6% | 95 MB / 34.9% |
| impossible | 349 MB / 12.5% | 211 MB / 7.1% | 64 MB / 10.4% |
| radar | 352 MB / 13.4% | 205 MB / 7.1% | 56 MB / 10.5% |
| cloudsea | 346 MB / 8.0% | 207 MB / 4.1% | 62 MB / 27.6% |
| startrails | 411 MB / 18.8% | 205 MB / 7.2% | 79 MB / 41.7% |
| blackhole | 513 MB / 8.6% | 363 MB / 0.4% | 159 MB / 98.9% |
| **average** | 359 MB / 12.8% | 212 MB / 5.4% | 67 MB / 31.8% |

Graphics memory (MB, dedicated + shared), average: web 209, gpu 175, cpu 0

RAM in use (working set), averaged over every wallpaper: 456 MB in 0.1.24,
152 MB in 0.2.0 on the GPU, and 83 MB in 0.2.0 on the CPU.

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
- **Rendering: CPU** is the light-memory choice. It uses 67 MB on average
  (53–95 MB, and 159 MB for the black hole) and no graphics memory: about a
  third of 0.2.0 on the GPU. The cost is CPU: 31.8% of a core on average at
  30 fps across two monitors. Paws, constellation, impossible, radar, sakura
  and big jellyfish use about 8–12%. The clock uses 60%, drape 55%, shimmer
  50% and the black hole 99%. This path suits PCs whose graphics card is the
  problem, not slow PCs.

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
- On the CPU path, the clock (60%) costs more than most moving wallpapers,
  and the black hole uses a whole core even at its DEC-2 rates. Both are
  worth a look before the notes quote the CPU path.
- This is one PC. A PC with only integrated graphics may differ, especially
  on the GPU path.
