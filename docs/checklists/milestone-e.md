# Milestone E: release candidate

The web engine is gone. Everything is checked once more on the release
commit, on both platforms.

## Gate: automatic

- [ ] every layer CI runs passes on the release commit (WS9-1)
- [ ] milestones A to D's gates, again, on this build
- [ ] Layer 7 on both platforms and paths: numbers against 0.1.24 (`perf-suite.ps1 -Compare perf\0.1.24.csv`) written into the release notes (WS9-3)
- [ ] Layer 8, the soak harness: `bun run test:soak -- -Exe <test copy> -Hours 24` passes, 24 h or more with no growth in memory, handles or threads, no log errors, a steady heartbeat

## Checklist: by eye

- [ ] the whole test matrix (docs/release-0.2.0-plan.md) on Windows, GPU and CPU paths, and on the Mac
- [ ] update from 0.1.x on both platforms: settings kept, Accessibility kept, the desktop restored before the swap
- [ ] 0.1.24 still downloadable; the notes say how to go back
- [ ] a week of daily use on each machine; logs reviewed
