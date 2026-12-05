# Native walls on the Mac: checklist (WS4-9)

What to run on the Mac, and what to look at, for the native renderer
(`native/`, wgpu on Metal). Written 2026-12-05 from Windows: everything below
compiles in CI's macOS job, but none of it has run on a Mac yet. Expect
fixes between rounds.

Tick each line with the date, or write what you saw instead. Keep the log
(`~/Library/Application Support/com.wajenaqv.afterglow/afterglow.log`) from
each session: it is the most useful thing to send back.

## 0. Get the build

The branch is `claude/ws4-macos-528e62` until it is merged into
`rust-improvements`.

```sh
git fetch && git checkout claude/ws4-macos-528e62
bun install
bun run tauri build
```

The app lands in `src-tauri/target/release/bundle/macos/AfterGlow.app`.
Quit any running AfterGlow first (menu bar → Quit). Native drawing is still
behind a switch, so start the app from Terminal with it on:

```sh
ls src-tauri/target/release/bundle/macos/AfterGlow.app/Contents/MacOS/   # the program's name
AFTERGLOW_NATIVE=1 src-tauri/target/release/bundle/macos/AfterGlow.app/Contents/MacOS/<name>
```

Without `AFTERGLOW_NATIVE=1` the same build draws the web wallpapers, as
0.1.24 does: that is the "before" for every comparison below.

The log should say, within a few seconds:

- `afterglow: <wallpaper> drawn natively`
- `afterglow: native wall drawing on Apple M…` (the graphics card)

If it says `native wall stopped (…)` or `couldn't start (…)`, the reason
after it is what to send back; the app falls back to the web wallpapers.

## 1. First look, without the app

From the `native` folder (needs Rust; nothing else of the app):

- [ ] `cargo test --lib live_mac -- --ignored --nocapture`
  prints the card driving the screen, every adapter, memory, each screen
  (position, size, scale), the local time, 12/24 hours, the time zone, and
  draws three characters JetBrains Mono lacks. It fails if one isn't drawn.
- [ ] `cargo run --release -- --window --demo --scene satin`
  an ordinary window, until Ctrl+C in Terminal. Satin moves, three coloured
  waiting apps appear after 2 s, a message every 8 s. Resting the cursor on
  a waiting app for a second makes it leave (Terminal prints `seen`).
  Sharp text, not blurry (it draws at the screen's scale).
- [ ] `cargo run --release -- --wallpaper --demo --scene jellyfish --seconds 30`
  the same behind the desktop icons on every screen, for 30 s.
  Terminal prints frame time and memory every 5 s: write two of those lines down.

## 2. The windows (WS4-1)

With the app running natively:

- [ ] The wallpaper is behind the desktop icons, on every screen, edge to edge (menu bar area included, under the notch too).
- [ ] Icons can be clicked, dragged and renamed; a right-click on the desktop shows Finder's menu (the windows let clicks through).
- [ ] It isn't in Cmd+Tab or in the Dock.
- [ ] Switch Spaces (three-finger swipe, Ctrl+→): the wallpaper is on every Space and doesn't slide with the switch.
- [ ] Mission Control: the desktop there is plain black (macOS draws its own copy of the system wallpaper; AfterGlow sets it black), the same as with the web wallpapers.
- [ ] A fullscreen app (Safari, green button): the strip beside the notch shows the app's black, not the wallpaper. Swipe back to the desktop: the wallpaper is there within a quarter of a second.
- [ ] Change wallpapers from the menu bar menu and from Settings: each switch is instant, no flash of white.
- [ ] Quit from the menu bar: the windows are gone and the system wallpaper you had before is back, on every Space.

## 3. Retina and two screens (WS4-2)

- [ ] On the MacBook alone: characters are the same size as with the web version (compare a screenshot of each, Cmd+Shift+3).
- [ ] The black hole (`blackhole`): smooth trails, not dashes (the 0.1.24 bug on 2x screens). Same for star trails, constellation and points.
- [ ] Clock and hover corners are in the corners, not off by a factor of two.
- [ ] With an external 1x screen: both screens drawn, characters the same size in points on both, the clock in the right corner of each.
- [ ] Unplug and plug the external screen while it runs: within ~3 s the walls are rebuilt for the new layout.

## 4. Colour (WS4-3)

The Metal layer is tagged sRGB so the colours match what WebKit showed. If it
weren't, everything would look more saturated.

- [ ] Satin, aurora and the jellyfish side by side with the web version
  (two screenshots, `AFTERGLOW_NATIVE=1` and without): the same colours, not stronger.
- [ ] Optional, exact: Digital Color Meter (in Utilities), "Display in sRGB", on the same spot of a still wallpaper (pause it from the menu): within a few units.

## 5. Text and the clock (WS4-4)

- [ ] The corner clock shows the Mac's own time (not one or two hours off: before this change it was UTC off Windows).
- [ ] System Settings → General → Date & Time → 24-hour time: off gives AM / PM in a clock set to "auto", on gives 24 h (restart the walls by switching wallpaper).
- [ ] The glow clock (jelly and eclipse looks) draws its digits in San Francisco, the same font as the web version on the Mac.
- [ ] A song with Japanese, Chinese, Arabic or emoji in its title in the now-playing card: the characters show, not gaps.
- [ ] The clock's place (a style that shows it) is your time zone's city.

## 6. The cursor (WS4-5)

- [ ] Hover corners and the hover clock open when the cursor rests in a corner over the bare desktop.
- [ ] Over a window, the menu bar or the Dock in that corner: nothing opens.
- [ ] Hover-to-dismiss: rest the cursor on a waiting app's light for a second; it leaves. Try it on jellyfish, satin and the black hole.
- [ ] With the external screen: the same on the second screen (it used to miss the cursor when the scales differ).
- [ ] With "hold Control" on in the hover settings: corners open only with Control held.

## 7. Power and sleep (WS4-7)

- [ ] On battery with "pause on battery" on: paused (Settings → performance says why). Same with Low Power Mode on while plugged in.
- [ ] Cover the desktop with windows ("pause when covered"): paused; after 5 minutes covered, the log says `asleep`, and memory drops (Activity Monitor). Uncover: drawing again within a second.
- [ ] Close the lid for a minute, open it: drawing again, no black screen, nothing odd in the log.
- [ ] Lock the screen (Ctrl+Cmd+Q) and unlock: drawing again.
- [ ] Let the display sleep (`pmset displaysleepnow`), wake it: drawing again.

## 8. Settings (WS4-8)

- [ ] Settings → performance: no CPU / GPU / automatic choice on the Mac; "drawing on: GPU" is still there.

## 9. The rest of the test matrix on the Mac

- [ ] Dock badges drive reactions: a new message in an app with a Dock badge (Messages, Mail) pulses its colour and adds a waiting light; reading it clears it.
- [ ] Every wallpaper: draws, its options apply live (Settings), a message, a waiting app, flash, echo, count.
- [ ] Overlay: each clock style in each corner; each corner action; the waiting list and calendar; the now-playing card with a real cover, rest on it to pause and play; OLED care.
- [ ] A second launch of AfterGlow opens Settings, doesn't draw a second set of walls.

## 10. When it goes wrong on purpose

Each one must end with a wallpaper on screen (the web one) and a line in the
log, never a crash or a black desktop. One at a time:

```sh
AFTERGLOW_NATIVE=1 AFTERGLOW_FAIL=<what> …/Contents/MacOS/<name>
```

- [ ] `adapter`
- [ ] `device`
- [ ] `window`
- [ ] `surface`
- [ ] `panic-start`
- [ ] `panic` (after 3 s, three times in a minute, then web wallpapers)
- [ ] `lost` (the same)

## 11. Numbers

Activity Monitor, the AfterGlow process (and, for the web version, its
WebKit processes added up), after a minute on each wallpaper, the MacBook
alone, clock and corners on:

| wallpaper | native CPU % | native Memory | web CPU % | web Memory |
|---|---|---|---|---|
| satin | | | | |
| jellyfish | | | | |
| black hole | | | | |
| aurora | | | | |
| planet | | | | |

## What isn't covered here

- Two graphics cards (an Intel MacBook Pro with a Radeon): the walls draw on the card driving the main screen (WS4-6). Only checkable on such a Mac.
- The edge strips and Settings previews are still web pages (WS5, WS6).
