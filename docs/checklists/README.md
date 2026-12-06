# Milestone gates and checklists (WS10-11)

Before the owner is asked to judge a milestone, it passes its gate: the
automatic test layers below, then the checklist of what needs eyes or real
hardware. One page per milestone:

- [A: native by default on Windows (GPU path)](milestone-a.md)
- [B: every wallpaper on the CPU too](milestone-b.md)
- [C: the Mac runs natively](milestone-c.md)
- [D: Settings and the edge light without web wallpapers](milestone-d.md)
- [E: release candidate](milestone-e.md)

## The test layers and how to run them

| Layer | What | Command | Where |
|---|---|---|---|
| 1 | unit tests | `cargo test --manifest-path src-tauri/Cargo.toml --lib` and `cargo test --manifest-path native/Cargo.toml --lib` | CI, every push |
| 2 | logic tests (waiting apps, hover on a simulated clock, overlay layout, cursor mapping, settings from 0.1.24) | `bun run test:logic` | CI (software adapter) |
| 3 | reference pictures from 0.1.24 | `archive/web-wallpapers/tools/references.html` (see `test-references/README.md`) | made once, by hand |
| 4 | picture tests, both renderers (one: `-- --renderer gpu` or `cpu`) | `bun run test:pictures -- --full <test-references/full>`; with the owner's list: `-- --renderer gpu --known test-references/known-gpu.txt` | CI (software adapter, one renderer a run: `known-gpu-software.txt`, `known-cpu.txt`) |
| 5 | reaction tests | `bun run test:reactions` | CI (software adapter) |
| 6 | app tests (GPU path; the CPU: `-Renderer cpu`) | `bun run test:app -- -Exe <test copy> -Identifier <its identifier> -Failures` | the owner's PC |
| 7 | performance and memory, a CSV per run in `perf/` | `bun run test:perf -- -Exe <test copy> -Identifier <its identifier>` | the owner's PC |
| 8 | soak harness | `bun run test:soak -- -Exe <test copy> -Hours 24` | the owner's PC, 24 h+ |
| 9 | manual checklist | the milestone's page | a person |

CI runs layers 1, 2, 4 and 5 on every push (`.github/workflows/tests.yml`).

The test copy for layers 6 to 8 is a release build with an identifier of its
own, so it keeps its own settings and log (`%APPDATA%\<identifier>\afterglow.log`)
and never hands over to another AfterGlow. Pick one no other running copy uses
(other sessions run test copies too), and pass the same one with `-Identifier`:

```powershell
bun run tauri build --no-bundle --config '{"identifier":"com.wajenaqv.afterglow.mytest"}'
```

then pass a copy of `src-tauri\target\release\afterglow.exe` as `-Exe`. A copy
that hands over to a running one with the same identifier ends at once; the app
test stops then and says so.

## Ticking

Each checklist line is ticked with the date and the machine, for example
`[x] 2026-12-20, owner's PC (RTX 5070, 2 monitors)`, or left open with what
was seen instead. The board (docs/board) carries the gate's status per
milestone; these pages carry the lines.
