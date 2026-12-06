# Milestone C: the Mac runs natively

Every wallpaper drawn natively on the Mac (GPU path, Metal), as on Windows.
The detailed first-session steps are in [docs/macos-native-checklist.md](../macos-native-checklist.md).

## Gate: automatic

- [ ] Layer 1, unit tests: green in CI's macOS job
- [ ] Layer 2, logic tests: `bun run test:logic` on the Mac (the hover test needs Metal; CI's runner may skip it)
- [ ] Layer 6 on the Mac (WS10-7): the app-test script ported and passing
- [ ] the cursor tests for a 1x screen beside a 2x one pass (`src-tauri/src/host.rs`, `native_cursor_on_a_second_mac_screen_with_another_scale`)

## Checklist: by eye, on the owner's Mac

- [ ] every wallpaper draws behind the icons on each screen, at Retina sharpness
- [ ] a 1x screen beside a 2x one: sizes and hover-to-dismiss right on both
- [ ] colours on a P3 screen match the web version (sRGB)
- [ ] the clock's characters (Core Text fallback)
- [ ] a fullscreen app pauses only its own screen
- [ ] Mission Control and Spaces: the wallpaper stays on every Space
- [ ] the notched MacBook: hidden under a fullscreen app
- [ ] sleep and wake, lid closed and opened, plugging a screen
- [ ] start at login (`~/Library/LaunchAgents/AfterGlow.plist` names /Applications/AfterGlow.app), Quit restores the desktop, update in place
- [ ] the overlay and the now-playing card (test matrix 2)
- [ ] a week as the daily wallpaper; the log reviewed
