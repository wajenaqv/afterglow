# AfterGlow 0.2.0: plan

Written 2026-12-05. Branch: `rust-improvements`.

## The goal

0.2.0 replaces the web wallpaper engine with the native Rust one, completely:

- every wallpaper and everything drawn on the desktop comes from `native/`, on Windows and macOS;
- every feature 0.1.24 has still works, with the same look;
- it is at least as stable as 0.1.24;
- a PC with no usable graphics card still gets animated wallpapers, from a native CPU renderer (owner's decision, 2026-12-05). No webview fallback.

After 0.2.0 the only webview left in the app is the Settings window.

## Where we are

Done on `rust-improvements` (Windows, behind `AFTERGLOW_NATIVE=1`):

- All 25 wallpapers on wgpu (Direct3D 12) with options, reactions, waiting apps, echo and count.
- The overlay: corner clock, hover corners (list, calendar, marks, actions), now-playing card, OLED care.
- Wired into the app: reactions, cursor, pause, sleep and wake, wallpaper switching, the renderer report.
- Checked behind the icons with the real cursor: hover-to-dismiss on every wallpaper that has waiting apps except impossible (lights too fast, same as the web) and the dark silicon board (same code as the other boards).
- Measured, both monitors, clock + corners + card on: satin 162 MB private and 0.9% of a core (web: 298 MB, 8.9%).
- The double-launch freeze is fixed (also on local main, not pushed; owner, 2026-12-05: it ships with the next bigger release, not a 0.1.25 of its own).

Measured and ruled out: the native GPU renderer on Windows' software adapter (WARP). At 1920x1080 it takes 12.8 cores for satin, 5.4 for jellyfish, 12.0 for the black hole. So a PC without a GPU needs a real CPU renderer.

## Workstreams

Each one ends with what "done" means. Sizes are relative (S, M, L, XL), not dates.

### 1. Native CPU renderer (XL)

Used when: no graphics adapter, only the software adapter, the device cannot be made, the device is lost and cannot be made again, or Settings → performance → Rendering is set to CPU.

**Design**

- No graphics device at all on this path. Each monitor has a pixel buffer in memory, drawn by Rust code on worker threads and put on screen with plain window calls (Windows: `SetDIBitsToDevice`; macOS: the layer's contents). This also skips the 150 MB the graphics drivers cost.
- The `Painter` trait gets a second method, `paint_cpu(&mut self, pixels, look) -> Option<String>`, next to `paint`. Scene state, reactions, waiting apps and hover tests are shared; only the drawing differs.
- One shared set of CPU building blocks in `native/src/cpu/`:
  - `glyphs`: glyph masks at 16 brightness levels (the same trick as the web's `makeMasks`), copied into the buffer, with the same ink-weight curve the shaders use;
  - `cells`: a grid of (colour, glyph) to pixels, for every scene that already lays out its cells in Rust;
  - `wash`: the blurred colour wash behind characters (sheen and glow families), worked out at cell size and scaled up;
  - `points`: additive soft points and blooms (glow family, attractor, silk, jellyfish samples);
  - `lines`: additive anti-aliased line segments (black hole trails);
  - `blit`: the overlay's bitmaps laid over the frame (they are already made on the CPU).
- Rows are split across threads (std threads, no new dependency unless measurement asks for one). Frame rate is capped lower than the GPU's, per wallpaper.
- Windows only. Every Mac that runs current macOS has Metal, so on the Mac the CPU path would only be reachable through the Rendering setting: no macOS presenter, and Settings hides "CPU" there.

**Per renderer family**

| Family | Wallpapers | CPU work |
|---|---|---|
| Cell grid (`night.rs`, `sprites.rs`) | radar, impossible, 3 silicon boards, circuit, sakura, constellation, star trails, clock (text styles) | Small: the cells are already made in Rust; needs `cells` and the CRT scanlines and vignette |
| Sheen (`sheen.wgsl`) | satin, marble, planet | Port each scene's cell light from WGSL to Rust, then `wash` + strokes or ramp |
| Glow (`glow.wgsl`, `water.wgsl`) | shimmer, pond, cloud sea | Port cell light, then `wash` + `points` |
| Night scene shaders | paws, radar and scope clocks | Port the per-cell shader maths |
| Points | attractor, silk, drape, glow clocks | `points`; attractor's 900,000 points need a lower count on the CPU |
| Strands | currents, magnet | Already traced in Rust; draw as cells |
| Jellyfish (`jelly.wgsl`) | jellyfish, big jellyfish | Port the sample maths (the web's `jellyfish.js` is the reference), 7x5 blur, glyphs |
| Lines (`trails.wgsl`) | black hole trails, sweep | `lines` + the lens table; the biggest risk, see Risks |

The web CPU renderers in `src/wallpapers/*.js` are the reference for each port: same maths, already tuned to match the GPU.

**Done when**

- Every wallpaper draws on the CPU path with reactions, waiting apps and hover-to-dismiss.
- CPU and GPU stills of every wallpaper match by the project's usual measure (total light within 3%, mean difference over a 32x18 grid under 5%), checked by a test program run over all 25 at their default looks, plus every palette and look (tints, looks, views, boards) of each.
- Budget, to be confirmed by measurement: one 1920x1080 monitor costs no more than 25% of one core on the heaviest wallpaper and under 10% on a typical one, counted over all its row threads together (two monitors cost twice). A wallpaper that cannot meet it gets a lower frame rate or less detail on the CPU, stated in Settings.
- Tested for real on a machine with no GPU: a Hyper-V VM (only the basic display adapter), plus the forced-failure switch from workstream 2. Not remote desktop: Windows 11 gives remote sessions the real graphics card by default and many clients turn the desktop background off, so it doesn't prove the CPU path. Do check what `screen_adapter` picks in a remote session (the "Microsoft Remote Display Adapter" is the main display there).

### 2. Choosing the renderer and recovering (M)

- At start: pick GPU when a hardware adapter exists and the device is made, otherwise CPU. The software adapter counts as "no GPU".
- Settings → performance → Rendering keeps Automatic, GPU and CPU, and shows what really draws each monitor and on which card.
- Device lost (driver update, crash, card removed): make it again; after two failures in a minute, switch to CPU and say so in Settings and the log. Never a black desktop.
- Nothing in the app panics when a device, surface or window cannot be made: every `expect` in `wall.rs` becomes a logged error and a fallback.
- A panic anywhere in the walls must not take the app down. Both release profiles set `panic = "abort"` (`src-tauri/Cargo.toml`, `native/Cargo.toml`), so today one bad index in a scene quits AfterGlow. Either let panics unwind and catch them at the walls thread (`catch_unwind`, then log, rebuild the wall, and after repeats fall back to the default wallpaper), or check every scene for code that can panic. Decide which, and measure what unwinding costs in binary size.
- The forced-failure switch starts from `AFTERGLOW_GPU=software` in `wall.rs` (Windows' software adapter, used for the WARP numbers above), extended with: no adapter, the device fails, the device is lost, a scene panics.

**Done when:** forcing each failure (an env switch for tests) ends in a drawn wallpaper and a log line, on both platforms, and a forced panic in a scene leaves the app running.

**Built (2026-12-05, Windows, step 1):** `wall.rs` reports a `Status` (starting, running on a card, ended with a reason) and has no `expect`s; the walls' thread catches panics (release builds now unwind; `logfile.rs`'s panic hook still ends the app for a panic on any other thread); the device-lost callback ends the walls. `nativewall.rs` `watch` (every pause tick) draws walls that stopped after running again, at most three times a minute; a fourth stop, or a failure while starting, turns native drawing off until restart. Until the native CPU renderer exists (WS1), "off" and Rendering = CPU mean the web wallpapers (they have their own CPU renderer); WS1 and WS8 replace that with the native CPU path. The software adapter is refused unless `AFTERGLOW_GPU=software`. `AFTERGLOW_FAIL=adapter|software-only|device|layer|window|surface|panic-start|panic|lost` forces each failure; `scripts/windows/native-failures.ps1` runs them all in a test copy and checks the log.

### 3. Native by default on Windows (M)

- Remove `AFTERGLOW_NATIVE`; the app always uses `native/`. Done 2026-12-06: native is the default on Windows; `AFTERGLOW_NATIVE=0` forces the web wallpapers, and macOS still needs `=1` until WS4 has run on a Mac.
- Monitor scales other than 100%, and mixed scales: text sizes, overlay positions, cursor mapping, the black hole's lines.
- Monitors plugged in, unplugged, rotated, resolution changed while running.
- Sleep and wake of the wall windows when covered, fullscreen games (Overwatch, CS2), battery, tray pause, OLED care's shift and cover seen live, rotation, the card's rest-to-pause run to the end.
- Explorer restart (the WorkerW goes away): rebuild.
- `prefers-reduced-motion` becomes the system's animation setting, read natively.
- Even frame pacing: check the native loop against the 30 fps rule (whole refreshes, fixed-step deadline).

**Done when:** the checklist in "Test matrix" passes on the owner's PC and a week of daily use shows no freeze, crash or black desktop in the log.

### 4. macOS (L)

- A wall host for macOS in `native/`: one borderless desktop-level window per screen with a Metal layer, made on the main thread, drawn from the walls' thread. Level, all Spaces, click-through, alpha 0 under a fullscreen app on a notched Mac, the black system wallpaper: the rules already in `platform/macos.rs`, applied to native windows.
- Retina: everything at scale 2, and a 1x screen beside a 2x one.
- Colour: Mac screens use the wider P3 colour range. WebKit converts the web wallpapers' sRGB colours for it; a Metal layer doesn't unless its colour space is set to sRGB, or every colour looks stronger than in 0.1.24. Compare side by side with the web version on the MacBook's screen.
- Core Text for characters missing from JetBrains Mono (Windows uses GDI today).
- The cursor in points; `desktop_at` for "only over the desktop".
- Which card on a two-card Intel Mac: the one driving the screen, as on Windows.
- Low Power Mode and battery pause, sleep and wake of the windows.
- Checked as it is written by CI's macOS job (push the branch). `cargo check --target aarch64-apple-darwin` from Windows is a quick first look, but crates whose build scripts need Apple's SDK may fail there. Run and fixed on the owner's Mac.

**Done when:** the Test matrix passes on the owner's Mac, including Dock badges driving reactions, Mission Control, Space switches, and Quit restoring the desktop; CPU and memory measured on Metal.

### 5. Settings without the web wallpapers (L)

Today Settings shows live previews, the corners page's picture and saved stills by loading the web wallpapers. For a full replacement these come from the native renderer.

- `native` renders any wallpaper off screen at any size (it already does for `--still`).
- Previews, two ways to compare (prototype both, measure, owner picks with open decision 3):
  - frames: Settings asks the app for frames of a wallpaper at card size (a custom `afterglow-preview://` address returning raw pixels, put into a canvas, about 10 fps, only for cards on screen). Every frame is read back from the graphics card and copied, per card.
  - windows: native child windows placed over the card rectangles of the Settings window, drawn by the walls' device directly. No copies, but they must follow scrolling, resizing and anything laid over the cards.
- The corners page: the native picture of the showing wallpaper with the real overlay drawn on it, and clicks mapped back to corners.
- Clock style tiles and the first-run wallpaper step: from the same preview source.
- Save a still: rendered natively at the screen's physical size, with or without the overlay.
- `tools/compare.html` and friends are replaced by a native compare program (GPU vs CPU, and against saved reference pictures): `bun run sheets` (native/src/bin/sheets.rs, WS5-7).

**Done when:** `src/wallpapers/` is no longer loaded anywhere in the app, and every Settings page that showed a wallpaper still does.

### 6. Edge strips, native (M)

The edge light (waiting apps as light at a screen edge while windows cover the desktop) is still a see-through webview window per monitor. Move it into `native/`: a click-through, see-through, topmost strip window per covered monitor, the four looks (thread, glyphs, embers, tide), made on demand and gone 15 s after nothing waits. On macOS this also removes the need for Tauri's `macos-private-api`.

Windows done 2026-12-06 (WS6-1, WS6-2): `native/src/edge.rs` (the looks, ported from `edgelight.js`) and `native/src/strips.rs` (layered click-through windows drawn on the CPU, no graphics device: two strips cost ~3.5 MB private and under 1% of a core at rest). `bun tools/edge-compare.js` draws web and native at the same moments: 39 of 40 the same (glyphs at 1x over black: 5.4% box difference, light within 1.4%). `scripts/windows/edge-native.ps1` tries it in a test copy. `AFTERGLOW_NATIVE=0` brings back the webview strips. macOS (WS6-3) takes the same API in a `strips_macos.rs`.

**Done when:** all four looks match the web ones on both platforms and no webview is created for them.

### 7. Leftovers from the port (S)

- Marble's hairline look (`look=lines`).
- Magnet's echo brightness opt-out.
- Impossible: slow the waiting lights or hold one while the cursor is near, so it can be dismissed (owner to pick).
- Star trails: move a waiting app's star when it turns off the screen.
- Memory high-water mark: after the black hole has shown, every wallpaper stays at 242 MB. Fix by making a fresh device when leaving a heavy wallpaper, or by smaller multisampled targets; measure both.
- Sakura's 7% of a core: move its per-frame layout off the main draw path or cache what doesn't change.
- Start at login: running any build with it switched on rewrites the registry entry to that build's path (the owner's now points at a debug build). Fix the entry on the owner's PC, and add "start at login points at the installed app" to the release checklist.

### 8. Removing the web engine (M)

- Take out of the app: `wallpapers/*.html`, `src/wallpapers/` scene and renderer code, `host.js` move to an archive folder outside the build, marked reference only (DEC-4); the wallpaper windows' webview path in `host.rs` and the WebGL settings are deleted.
- Keep what Settings itself needs.
- `palettes.js` stays the one place for wallpaper colours until `native/wallcolours.rs` is generated in the build instead of by hand; then decide which side owns them. Done 2026-12-06 (WS8-2): `bun run colours` makes it, and CI fails (`bun run colours -- --check`) while it is out of date, so palettes.js owns them for now. Removing the web engine must keep `palettes.js` and `clockcolours.js` (Settings' clock page uses them too); moving the colours into Rust for good is a later choice.
- Update CLAUDE.md's "Rules for wallpapers": a new wallpaper needs a native GPU and a native CPU renderer that match.

**Done when:** a release build contains no wallpaper JavaScript. The installer will likely grow, not shrink: the wallpaper JS is about 1.3 MB in `dist/`, and wgpu alone makes the native test program 6.5 MB. The gain is memory and CPU, not download size.

### 9. Release (M)

- CI already builds `native/` on Windows and macOS (`src-tauri` depends on it). New: run its tests, and the GPU/CPU compare on a Windows runner without a GPU (which also tests the CPU path on every push).
- Version 0.2.0 in `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`.
- The in-app update from 0.1.x to 0.2.0 tried on both platforms: settings kept, Accessibility kept on the Mac, desktop restored before the swap. Settings part (WS9-2, 2026-12-06): every wallpaper, option, clock style and renderer 0.1.24 offered loads and reaches the native wallpaper (tests in settings.rs); 59 of 193 choices still have no native CPU version, so Rendering = CPU needs the web engine for them until WS1 covers them.
- Release notes, README numbers, the website's claims (memory, CPU) from real measurements. Measured (WS9-3, 2026-12-06): `docs/release-0.2.0-numbers.md`, every wallpaper on the owner's PC with `bun run test:perf` and `scripts/windows/perf-table.ps1`. GPU path 212 MB private, 5.4% of a core on average, against 0.1.24's 359 MB, 12.8%. CPU path (every wallpaper native since WS1 round 3, measured again on fb23361): 67 MB, 31.8% of a core.
- A way back: 0.1.24 stays downloadable, and the release notes say how to return to it. Steps in `docs/way-back-to-0.1.24.md` (WS9-4, 2026-12-06); `scripts/windows/way-back.ps1` passes on Windows (0.1.24 -> 0.2.0 -> 0.1.24 -> 0.2.0 test copies, every setting kept). Not tried: the installer downgrade itself, the Mac.

### 10. Testing (L)

Today: about 60 Rust unit tests in `src-tauri`, one in `native/`, a few live tests behind `--ignored`; CI only builds, it runs none of them. Everything else (looks, reactions, hover-to-dismiss, pausing, memory) is checked by hand. 0.2.0 swaps the whole drawing engine, so "same look, same features, as stable" needs tests that run without anyone watching. Layers, cheapest first:

1. **Unit tests in CI.** `cargo test` for `src-tauri` and `native/` on Windows and macOS on every push. A failing test fails the build.
2. **Logic tests for native.** No pictures: waiting apps (places kept, seen, leaving, flash, carried over a wallpaper switch), each scene's hover test (`over`: a cursor resting on a waiting app's spot for 0.8 s of simulated time calls `on_seen`), overlay layout (clock and corners per corner, size and monitor scale), cursor mapping between monitors and scales, settings migration from 0.1.24 files, renderer choice (WS2-1) with faked adapters.
3. **Reference pictures from 0.1.24.** Before anything else changes: stills of every wallpaper and option (tints, looks, views, boards) from the web version at fixed moments, sizes 1920x1080 and 1080x1920 and a 2x screen, plus the overlay (clock styles, corners, card). Stored with their light measurements. This is what "the same look as 0.1.24" is checked against after the web engine is gone.
4. **Picture tests.** The native renderer draws the same stills headless (`--still` grows into a test runner) and they are compared with the references and GPU against CPU: total light within 3%, mean difference over 32x18 under 5%. A failure writes the pictures side by side and the difference to a report.
   WS10-4 notes, the GPU failures sorted (2026-12-06, on rust-improvements c6172c1). There were 65 of 238 at first. Fixed: portrait jellyfish, big jellyfish and paws, because the web's stills size their characters freely (`H / 105`, no 12 px cap) and native kept the cap. `FontSize::free_in_still` now does the same for jellyfish, paws and sakura, which leaves 62.
   - **Changes the owner approved since 0.1.24 (stale references):** none of them show in these stills. Since v0.1.24 the web code changed only in impossible's waiting lights (DEC-1, which needs waiting apps), star trails (WS7-4, which passes) and comments.
   - **Random on both sides (WS10 decides):** the 14 clock stills of the default look, tints, hours and fill: the glyph dice are a README known gap. Grid 31-45%, but the light is also 9-14% brighter, so something real may be under the noise. Sakura ×8: the petals, grid 15-20%, light +5-7%. Constellation t137, pair, sitting and yarn: random stars on a dark scene, grid 5-7%, light within 1.5%. These need seeded dice on both sides, or a looser check for these wallpapers. That is a WS10 call.
   - **Real differences still to fix:**
     - Clock text styles: bars, extruded, flip-dot, hatch (light 0.83), radar (1.22), rain, slant, text (0.88), words.
     - The points family is evenly brighter with the same shapes, which points at the shared glyph pass (ink power) rather than the scenes: attractor ×7 at +3.4-4.6%, silk ×6 at +3.0-3.8%, drape ×6 at +3.2-3.8%.
     - Silicon, dark and processor with `crt=0` are 4-6.5% darker: the filled characters without scanlines.
     - Marble tint green +4.2% and grey +5.2%.
     - Big jellyfish grey +8.4%.
     - Impossible stairs is 4.1% darker.
   - **Limits possibly too tight:** radar t137, ice and white (+3.2-3.9%, grid about 4%) and circuit portrait (+3.2%) are the same pictures, just slightly brighter. A 4% light limit would pass them, along with most of silk and drape, but it would also hide the points-family offset. Loosen only after that offset is understood (WS10).
5. **Reaction tests.** Scripted timelines on a test clock: a message, a waiting app, a flash, echo and count at set moments; frames checked for the reaction's colour in the right place and fading over the afterglow.
6. **App tests.** A test copy of the release build (own identifier and `AFTERGLOW_PORT`) driven from a script: start, switch through every wallpaper, signals and jobs over the endpoint, tray pause, sleep and wake, settings changes, quit; checked through the log and the endpoint (no screenshots needed). Includes the forced failures from WS2-4 and the double launch. Windows first, then macOS.
7. **Performance and memory.** `native/bench.ps1` and `scripts/windows/measure-memory.ps1` become one suite: five wallpapers, both paths, private memory, RAM, graphics memory, CPU, card load, written to a CSV and compared with 0.1.24's numbers and the last run; a rise over 10% is flagged. Needs a real graphics card, so it runs on the owner's PC before each milestone, not in CI.
8. **Soak harness.** A test copy left running for 24 h or more, switching wallpapers and receiving random signals, while a watcher records memory, handles and threads, log errors and a heartbeat (a frozen walls thread shows). Next to the daily-use soak, not instead of it. Built (WS10-9, 2026-12-06): `bun run test:soak -- -Exe <test copy> -Hours 24` (`scripts/windows/soak.ps1`). Every 10 s it writes a row to `perfsoak-*.csv`: memory, CPU, graphics, handles, GDI/USER objects, threads, the walls' windows and how fast the endpoint answers. On a schedule it switches wallpapers, sends signals, pauses and resumes, and covers the monitors so the walls sleep and wake; each step is checked in the log. At the end it reports crashes, freezes, black desktops, log trouble and growth per hour. First hour on the owner's PC: PASS. 29 switches, 125 signals, 6 pause/resume and 4 sleep/wake cycles, all as expected; no crash, freeze, black desktop or trouble in the log; handles, threads and GDI/USER flat. Memory follows the wallpaper (183–347 MB) and ended below where it started. GET / took 1–6 s eleven times out of 359.
9. **Manual checklist.** What needs eyes or real hardware (fullscreen games, the real cursor behind the icons, plugging monitors, Mission Control, how it looks) as a checklist per milestone, ticked with date and machine, kept on the board.
10. **CI without a GPU.** The Windows runner runs layers 1-5 on the CPU path on every push (and the GPU path on the software adapter at small sizes if it's fast enough); macOS runs 1-2, and 4 if its runners offer Metal.

**Gates:** each milestone passes its layers before the owner is asked to judge it. A: 1, 2, 6 on Windows, 7, checklist A. B: adds 3, 4, 5 on the CPU path. C: 1, 2, 6 and the checklist on the Mac. D: picture tests for previews and stills. E: everything, plus the soak harness and both daily soaks.

**Done when:** every layer runs from one command each (`bun run test:<layer>` or a script), CI runs its share on every push, and the gate for each milestone is written on the board.

## Test matrix

What the app tests (layer 6) and the manual checklist (layer 9) cover together. Run on Windows (GPU path and CPU path) and on macOS (GPU path):

1. Every wallpaper: draws, options apply live, a message, a waiting app, hover-to-dismiss with the real cursor, flash, echo, count.
2. Overlay: every clock style in each corner, hover and always-on; every corner action; waiting list and calendar; now-playing card with a real cover, pause and play by resting; corner colours, haze, fade.
3. Pausing: tray, fullscreen app, battery, covered monitor, OLED rest; reactions held and replayed.
4. Monitors: one, two, mixed scales, portrait, plug and unplug, sleep and wake of the PC.
5. Lifecycle: start at login, double launch, Quit restores the desktop, update in place, Explorer or Dock restart.
6. Soak: a week as the owner's daily wallpaper on each machine, log reviewed.
7. Numbers: private memory, RAM, graphics memory, CPU and card load for five wallpapers per platform and path, against 0.1.24.
8. Failures: each forced failure from workstream 2, including a panic in a scene.

## Order

0. Workstream 10's first pieces: unit tests in CI, and the reference pictures from 0.1.24 (before anything that changes the look). Then testing runs alongside everything: each piece of work adds the tests for what it changes, and each milestone passes its gate.
1. Workstream 2's skeleton (renderer choice, no panics), so the CPU path has somewhere to plug in.
2. Workstream 1: building blocks, then the cell-grid family (most wallpapers for least work), then sheen, glow, jellyfish, points and strands, lines last.
3. Workstream 3 in parallel on the owner's PC: native by default in a build the owner runs daily. The soak starts here.
4. Workstream 4: macOS host written and type-checked, then sessions on the owner's Mac.
5. Workstreams 5 and 6.
6. Workstream 7 as things come up; 8 once 5 and 6 are done; 9 last.

Milestones the owner can judge:

- **A:** a build that is native by default on Windows, GPU path only, for daily use.
- **B:** the same build draws every wallpaper with `Rendering: CPU`.
- **C:** the Mac runs natively.
- **D:** Settings and the edge light no longer load web wallpapers.
- **E:** web engine removed, release candidate.

## Risks

- **Black hole trails on the CPU.** About half a million line segments a frame; the web canvas version took 76% of a core on two monitors. It may need fewer orbits and a low frame rate on the CPU path, which is a visible difference. Measure early (first item of the lines family) and bring the result to the owner.
- **CPU budget in general.** The targets above are guesses until the first family is measured. If a typical wallpaper costs far more than 10% of a core at 1080p, the plan needs rethinking before the other families are ported.
- **Two renderers per wallpaper for good.** Every future wallpaper needs both, and they must match. The picture tests in CI (workstream 10) are what keep that honest.
- **Reference pictures too big for the repository.** Every wallpaper and option at three sizes is hundreds of pictures. Commit small versions with their measurements; keep full-size ones outside git (or in a release asset) and fetch them for the tests.
- **macOS cannot be run from the Windows PC.** Type-checking catches syntax, not behaviour. Expect several sessions on the Mac.
- **The WebView2 "failed to create webview" errors** (0x8007139F) seen in a long-running 0.1.24 are unexplained. Native walls remove most webview creation, but Settings still uses one; if it shows up again, it needs its own investigation.
- **Graphics driver memory.** The 150 MB floor on the GPU path comes from the drivers and will not go away; on PCs with two cards both vendors' drivers load. Loading only the chosen card's driver has not been tried.

## Open decisions for the owner

Asked as question cards in chat when the work reaches them (options, a recommendation first); answers are recorded here and on the board (docs/board).

1. ~~Impossible's waiting lights: slower, or held while the cursor is near?~~ Decided 2026-12-05: slower.
2. On the CPU path, is a lower frame rate and less detail for the heaviest wallpapers acceptable, or should those wallpapers be hidden there?
3. Previews in Settings: live (about 10 fps) or stills that animate on hover? And drawn as frames copied into the page or as native windows over the cards (workstream 5)?
4. ~~Keep the web wallpaper source in the repository after 0.2.0 (as history and reference), or delete it outright?~~ Decided 2026-12-06: move it to an archive, out of the app's build and clearly marked as reference only.
5. ~~Panics in the walls: unwind and recover, or keep `panic = "abort"` and check every scene (workstream 2)?~~ Decided 2026-12-05: unwind, catch and recover.
