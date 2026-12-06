# Milestone A: native by default on Windows, GPU path

A build the owner runs every day: every wallpaper drawn by the native GPU
renderer behind the desktop icons, nothing worse than 0.1.24.

## Gate: automatic

- [ ] Layer 1, unit tests: green in CI on the milestone's commit (Windows and macOS)
- [ ] Layer 2, logic tests: `bun run test:logic` passes (known failures only, each listed with its reason)
- [ ] Layer 6, app tests: `bun run test:app -- -Exe <test copy> -Identifier <its identifier> -Failures` passes every check, including the forced failures
- [ ] Layer 7, numbers: `bun run test:perf -- -Exe <test copy> -Identifier <its identifier> -Paths gpu` run, no rise over 10% against the last run; the CSV kept

## Checklist: by eye, on the owner's PC

Wallpapers (test matrix 1):

- [ ] every wallpaper draws behind the icons, at the right size on each monitor
- [ ] options change live from Settings (tint, look, view, board) without a black flash
- [ ] a message glows in its app's colour and fades
- [ ] a waiting app's light: hover-to-dismiss with the real cursor, on every wallpaper (rest 0.8 s)
- [ ] flash, echo and count look as in 0.1.24

Overlay (test matrix 2):

- [ ] every clock style in each corner, on hover and always on
- [ ] every corner action works
- [ ] waiting list and calendar
- [ ] now-playing card with a real cover; pause and play by resting on it
- [ ] corner colours, haze and fade

Pausing (test matrix 3):

- [ ] Pause from the tray: the wallpaper stops, messages are held and replayed on resume
- [ ] a fullscreen game or video pauses it
- [ ] a monitor covered by windows pauses it; after 5 minutes it sleeps and wakes when uncovered
- [ ] on battery (a laptop), when the rule is on
- [ ] OLED rest goes black after the chosen minutes and comes back on input

Monitors (test matrix 4):

- [ ] one monitor, two monitors, mixed scales, a portrait monitor
- [ ] plug and unplug a monitor while it runs
- [ ] the PC sleeps and wakes

Lifecycle (test matrix 5):

- [ ] starts at login, and the entry points at the installed app (`HKCU...CurrentVersionRun`, `AfterGlow`), not a build in the repo
- [ ] a second launch opens Settings of the first, no second set of wallpapers
- [ ] Quit from the tray puts Windows' own desktop picture back
- [ ] Explorer restarted (Task Manager): the wallpaper comes back
- [ ] update in place from the previous build: settings kept

Daily use:

- [ ] a week as the daily wallpaper; the log reviewed (no PANIC, no "native wall stopped")
