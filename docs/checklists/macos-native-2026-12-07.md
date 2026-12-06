# Mac check of the native walls (WS4-9), 2026-12-07

Branch `mac-native-check` (from `rust-improvements` at 5e9446e). Test copy
`com.wajenaqv.afterglow.nativetest`, port 47834, `AFTERGLOW_NATIVE=1`.

**This Mac:** MacBook with an Apple M5 (Mac17,4), macOS 26.6 (25G72), one built-in
Liquid Retina screen, 1920 x 1243 pt at 2x (60 Hz, no ProMotion), no external screen.
It's someone else's laptop: three users logged in (two besides the owner, one of
them macOS's own `_mbsetupuser` left over from setup), and 24 days without a
restart. WindowServer sat at 35-40 % of a core with AfterGlow off, and the whole Mac
felt sluggish, which made the checks by eye slow. Not AfterGlow's doing (measured with
and without it), but it colours "feels slow" anywhere below.

## The kit (`scripts/macos/native-check.sh`)

Second run, after the fixes: **19 passed, 0 failed**, 13 min.

| | |
|---|---|
| unit, hover, live tests (native and app) | pass |
| reaction tests on Metal | 5 of 5 (after 9a82aee) |
| picture tests on Metal | 221 of 246 stills (Windows: 173 of 238). Left: black hole (9, darker on Metal, below) and 16 clock stills that don't depend on the time of day |
| test program behind the icons, 30 s | pass |
| test copy drawn natively: start, endpoint, messages, flash, count, job, pause, resume, all 25 wallpapers, second launch | pass |
| forced failures (adapter, software-only, device, window, surface, panic-start, panic, lost) | 8 of 8 |

### Numbers (one screen, 20 s each after 10 s; the walls shown throughout)

| wallpaper | native | web |
|---|---|---|
| satin | 6.2 %, 190 MB | 10.3 %, 347 MB |
| jellyfish | 9.8 %, 194 MB | 14.3 %, 352 MB |
| blackhole | 7.3 %, 248 MB | 13.5 %, 475 MB |
| planet | 6.3 %, 190 MB | 10.1 %, 348 MB |
| marble | 6.1 %, 190 MB | 10.1 %, 346 MB |

(CPU = one core. Web = the app plus the WebKit processes it started. The first run's
numbers, 1.1 % everywhere, were of walls hidden under the fullscreen Claude window:
macOS hides the walls under a fullscreen app whatever the pause rules say.)

## By eye

| check | result |
|---|---|
| behind the icons, edge to edge, the strip under the notch too | pass (also the window list: 1920 x 1243 pt, between the system wallpaper and Finder) |
| icons click, drag, rename, desktop right-click | not reported |
| every Space, no slide | pass, but a switch **freezes the wall 120-330 ms** (macOS gives no drawable during the slide; measured with AFTERGLOW_SLOW). The leap after it is fixed (713613d); the freeze is macOS's |
| Mission Control plain black | pass |
| fullscreen app: notch strip black, back after | pass |
| switch wallpapers, no white flash | pass |
| characters the size of the web version, sharp | pass (by eye) |
| black hole trails | **fail, fixed**: white dashes over the trails (ec4fc35). Now smooth; a little dimmer than the CPU version on Metal |
| star trails, constellation | pass |
| clock and hover corners in the corners, Mac's own time | pass |
| external 1x screen, unplug and plug | not tested (no external screen) |
| colour beside the web version | satin, planet: same. Jellyfish skipped (the colour space is set once for every wallpaper) |
| 24-hour off: AM / PM | skipped |
| glow clock (jelly, eclipse) in San Francisco | skipped |
| now playing: Japanese, Arabic, emoji | skipped |
| hover corners only over the bare desktop | skipped |
| hover-to-dismiss | jellyfish, black hole: pass. Satin: skipped |
| battery / Low Power Mode pause | pausing switched on and off in the log; why not confirmed |
| lid closed, lock and unlock | skipped |
| Reduce motion | skipped |
| 120 Hz (ProMotion) | n/a (60 Hz screen) |
| Dock badges (Messages / Mail) | skipped |
| Settings → performance: no renderer choice, "drawing on" the card | not reported |
| Quit from the menu bar: walls go, own wallpaper back | pass |

## Fixed on this branch

| commit | what |
|---|---|
| 6e7118a | Mac live tests hung for good: `running_apps` / `visible_frames` waited for the main queue, which libtest never runs. In a test they read on the calling thread |
| 33f1343 | the kit: named the test program's binary, switched jobs on (/job answered 400), `AFTERGLOW_AWAY_SECS` (messages were held as missed), waited for in-place wallpaper switches (`native wall switched to <w>`); the app logs when a fullscreen app hides the walls and the kit marks such numbers not valid |
| 9a82aee | **app:** the clock ignored the frozen time on macOS (`Moment::now`), so tests and stills drew the real time (the clock's reaction test failed or passed by the hour; clock stills off their 10:08 references). Also the kit's not-valid check |
| 713613d | **app:** after a Space switch the scene leapt ahead (real-time clock over a 120-330 ms stall). Mac walls run the scenes on their own clock, at most 0.1 s a frame. `AFTERGLOW_SLOW=1` prints stalled frames |
| ec4fc35 | **app:** black hole on Metal: white dashes over the trails, from pow() of a just-negative number (NaN) at a streak's tail. Clamped, GPU and CPU |

## Left open

- The black hole on Metal is about 0.77x the reference's light (CPU 0.98x): likely
  Metal drawing multisampled hardware lines thinner. Drawing the trails as thin quads
  would make it the same everywhere.
- The skipped checks above, and the external screen, on a Mac that isn't sluggish.
- The kit stops the test copy with kill, so between runs the system wallpaper can
  stay black until the kit's own restore at the end (it did, and was put back).
