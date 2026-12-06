# Native walls on the Mac: checklist (WS4-9)

The owner's Mac session for the native renderer (`native/`, wgpu on Metal).
Everything below compiles and its unit tests pass in CI's macOS job, but none
of it has run on a Mac yet. Expect fixes between rounds.

About an hour: 30 minutes of the kit, unattended, then 25 minutes of looking.

## 1. The kit (30 min, leave the Mac alone)

Quit your AfterGlow first (menu bar → Quit). In a checkout of the branch
(Rust, bun and Xcode's command line tools installed):

```sh
git fetch && git checkout <the branch> && git pull
scripts/macos/native-check.sh
```

It builds a test copy with its own settings and port, then runs, without a
person: the unit, logic, hover and live tests (graphics card, screens, Core
Text, the clock, power, media), the reaction and picture tests on Metal, the
test program behind the icons, the test copy drawn natively (every native
wallpaper over the endpoint, messages, flash, a job, pause, a second launch),
CPU and memory on five wallpapers both ways, and every forced failure. It puts
your system wallpaper back at the end, even after Ctrl+C.

Send back `native/target/macos-check/<date-time>/report.md` (the last line
the kit prints says where). `--quick` skips pictures, reactions and numbers
(about 12 min); `--with-sleep` also sleeps the display for 10 s.

## 2. What needs eyes (25 min)

Start the test copy drawn natively, from the same checkout:

```sh
AFTERGLOW_PORT=47834 src-tauri/target/release/afterglow
```

(native is the only path since WS8-1; 0.1.25's web wallpapers are the comparison).
Its menu bar icon is the usual one; Quit from there at the end (that also
checks the last line below). Tick each line with the date, or write what you
saw.

The windows (WS4-1)
- [ ] Behind the desktop icons on every screen, edge to edge, the strip under the notch too.
- [ ] Icons can be clicked, dragged and renamed; a right-click on the desktop shows Finder's menu.
- [ ] Switch Spaces (Ctrl+→): on every Space, and it doesn't slide with the switch.
- [ ] Mission Control: the desktop there is plain black, as it was in 0.1.25.
- [ ] A fullscreen app (green button): the strip beside the notch is the app's black. Back on the desktop, the wallpaper is there within a quarter of a second.
- [ ] Switch wallpapers from the menu bar: no flash of white.

Retina and two screens (WS4-2)
- [ ] Characters the same size as the web version (a screenshot of each, Cmd+Shift+3), and sharp.
- [ ] The black hole: smooth trails, not dashes. Star trails and constellation the same.
- [ ] The clock and hover corners in the corners, not off by a factor of two.
- [ ] With an external 1x screen: both drawn, characters the same size in points, clock in each corner. Unplug and plug it: rebuilt within ~3 s.

Colour (WS4-3)
- [ ] Satin, planet and the jellyfish beside the web version: the same colours, not stronger.

Text and the clock (WS4-4)
- [ ] The corner clock shows the Mac's own time; with System Settings → Date & Time → 24-hour time off, AM / PM (switch wallpaper to restart the walls).
- [ ] The glow clock (jelly and eclipse looks) in San Francisco, as the web version.
- [ ] A song with Japanese, Arabic or emoji in its title in the now-playing card: characters, not gaps.

The cursor (WS4-5)
- [ ] Hover corners and the hover clock open over the bare desktop, not over a window, the menu bar or the Dock.
- [ ] Hover-to-dismiss: send a waiting app (`curl -X POST http://127.0.0.1:47834/signal -d '{"source":"test","kind":"new"}'`), rest the cursor on its light for a second: it leaves. On jellyfish, satin and the black hole.
- [ ] The same on the external screen.

Power and sleep (WS4-7)
- [ ] On battery with "pause on battery" on: paused (Settings says why). Low Power Mode while plugged in: the same.
- [ ] Close the lid for a minute and open it; lock (Ctrl+Cmd+Q) and unlock: drawing again, no black screen.

Motion
- [ ] System Settings → Accessibility → Display → Reduce motion on: the wallpaper holds still (about one frame a second); off again: it moves within ~2 s.
- [ ] On a 120 Hz screen (ProMotion) at 30 fps: frames come every 4 refreshes, evenly (no judder in the jellyfish rising).

Dock badges and the rest
- [ ] A new message in Messages or Mail pulses its colour and leaves a waiting light; reading it clears it.
- [ ] Settings → performance: no CPU / GPU / automatic choice on the Mac (WS4-8); "drawing on" names the card.
- [ ] Quit from the menu bar: the windows go and your own system wallpaper is back, on every Space.

## Not covered

- Two graphics cards (an Intel MacBook Pro with a Radeon): the walls draw on the card driving the main screen (WS4-6). Only checkable on such a Mac.
- The edge strips and Settings previews on the Mac: native since WS5 and WS6, not in this list yet.
