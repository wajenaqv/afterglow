# Milestone B: every wallpaper on the CPU too

The milestone A build, plus Rendering: CPU (Settings → performance) draws
every wallpaper without a graphics card.

## Gate: automatic

Everything in [milestone A's gate](milestone-a.md), and:

- [ ] Layer 4, picture tests on the CPU: `bun run test:pictures -- --renderer cpu --full <test-references/full>`: no still lacks a CPU version ("skipped: no CPU version yet" is 0), and CPU against GPU within the limits (light 3%, grid 5%) or listed
- [ ] Layer 4 in CI: the CPU run against `test-references/known-cpu.txt` passes
- [ ] Layer 5, reaction tests: `bun run test:reactions` passes (known failures listed)
- [ ] Layer 6 on the CPU: `scripts\windows\app-tests.ps1 -Exe <test copy> -Renderer cpu` passes
- [ ] Layer 7 on the CPU: `scripts\windows\perf-suite.ps1 -Exe <test copy> -Paths cpu`: within the budget (a typical wallpaper under 10% of a core at 1080p, the heaviest under 25%), no rise over 10%

## Checklist: by eye

- [ ] every wallpaper with Rendering: CPU looks like its GPU version, side by side
- [ ] a lower frame rate or less detail on the heaviest wallpapers is stated in Settings (DEC-2)
- [ ] hover-to-dismiss, message, flash, echo and count on the CPU path
- [ ] the corners (clock, hover corners, card) on the CPU path
- [ ] a PC with no graphics card (or the card disabled in Device Manager) starts on the CPU by itself (WS1-19)
