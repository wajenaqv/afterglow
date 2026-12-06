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
| 3 | reference pictures from 0.1.24 | `tools/references.html` (see `test-references/README.md`) | made once, by hand |
| 4 | picture tests | `bun run test:pictures -- --full <test-references/full>`; the CPU: `... --renderer cpu` | CI (software adapter, known-failure lists) |
| 5 | reaction tests | `bun run test:reactions` | CI (software adapter) |
| 6 | app tests | `powershell -File scripts\windows\app-tests.ps1 -Exe <test copy> -Failures` | the owner's PC |
| 7 | performance and memory | `powershell -File scripts\windows\perf-suite.ps1 -Exe <test copy>` | the owner's PC |
| 8 | soak harness | not built yet (WS10-9) | the owner's PC, 24 h+ |
| 9 | manual checklist | the milestone's page | a person |

The test copy for layers 6 and 7 is a release build with its own identifier,
so it keeps its own settings and never hands over to the AfterGlow in use:

```powershell
bun run tauri build --no-bundle --config '{"identifier":"com.wajenaqv.afterglow.apptest"}'
```

then pass `src-tauri\target\release\afterglow.exe` (or a copy of it) as `-Exe`.

## Ticking

Each checklist line is ticked with the date and the machine, for example
`[x] 2026-12-20, owner's PC (RTX 5070, 2 monitors)`, or left open with what
was seen instead. The board (docs/board) carries the gate's status per
milestone; these pages carry the lines.
