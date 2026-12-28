# Architecture

AfterGlow is a Tauri v2 app: Rust for the windows, tray, connectors and the wallpapers themselves (`native/`, drawn with wgpu or on the CPU), vanilla JS (Vite) for the Settings window. Each file says more at the top.

```
src-tauri/src/
  host.rs        wallpaper windows behind the icons; cursor, pause and monitor loops
  platform/      the per-OS part (WorkerW on Windows, desktop window level on macOS)
  signals.rs     signals in, reactions out to the wallpapers
  apps.rs        the apps heard from: allowed or blocked, what each one does
  connectors/    watchers that turn other apps' activity into signals
  awake.rs       keeps the computer awake, by hand or while chosen apps run
  tools/         small things for the computer: monitors, sound, focus, … (Settings → tools)
  endpoint.rs    the local endpoint (POST 127.0.0.1:47811/signal)
  settings.rs    saved choices; tray.rs, extras.rs, updates.rs, logfile.rs
  reports.rs     problem reports: kept on the computer, sent only by hand
src/
  main.js        the Settings window (index.html), terminal.js its look
  toolspage.js   the tools' pages, one file each in tools/
  panel.js       the tools' panel by the tray icon (panel.html)
  wallpapers/    the catalog, palettes and clock styles Settings shows
native/          the wallpapers, edge light and corners, drawn natively
  src/scenes/    one file per wallpaper (a Scene), its shaders beside it
counter/         the Worker update checks and downloads go through (not part of the app)
```

What the app sends over the network, and to whom: [what-afterglow-sends.md](what-afterglow-sends.md).

## From a message to a glow

A connector reports how many messages each app has waiting. `signals.rs` turns a change into a signal (`new`, `unread`, `clear`, `flash`), applies what the user chose for that app (`apps.rs`: allowed or blocked, pulse or flash, colour), and sends a reaction to every wallpaper:

- `pulse`: a gentle brightening in the app's colour that fades (its afterglow)
- `count`: how many messages are waiting in all
- `lanterns`: what waits for you: apps with something waiting, and jobs that need you or failed (a finished job only pulses). Resting the cursor on one marks it seen, and so does bringing its app or window forward (`opened.rs`)
- `flash`: the whole scene brightens

Reactions that arrive while nobody is watching are held and replayed. AfterGlow keeps which app and how many, never message content. Sign-in tokens stay in the OS keychain.

## Wallpapers

- Drawn natively (`native/`, one wall per monitor behind the icons): a wallpaper has a GPU renderer (wgpu) and a CPU one that look the same, picked in Settings, with the CPU as the fallback. `bun run sheets compare` shows them side by side and `bun run test:pictures` checks them. One with no CPU version isn't drawn without a graphics card: the system's own wallpaper shows.
- The walls pace frames, pause and sleep for every wallpaper; a wallpaper draws a frame for the time it's given and looks complete without the cursor.
- Windows behind the icons get no mouse events, so the app polls the cursor and hands it to the walls.
- Settings' previews, stills and the wallpaper page's live picture are drawn by the same code off screen (`previews.rs`).
- Add one in `native/src/scenes.rs`, `src/wallpapers/catalog.js` and `WALLPAPERS` in `settings.rs`.

## Tools

`src-tauri/src/tools/`, one file per tool; `mod.rs` lists them (`IDS`) and says the rules they keep:

- Each is switched on by itself, and an off tool does nothing: no thread, no keys, no place in the panel. One that changes something on the computer itself (`CHANGES`) starts off, says so on its page, and puts things back when it's switched off.
- What a tool draws over windows goes through see-through, click-through windows (`glass.rs`, `native/src/glass.rs`), never over a fullscreen game. What belongs on the wallpaper is drawn by the walls (`native/src/overlay/`).
- The panel (`panel.rs`) and the local endpoint take the same typed lines ("focus 25", "sound desk"): `line.rs`.
- Every tool works on Windows and on a Mac. What differs is in files named after the system: `macos.rs`, `ddc_macos.rs` and `sound_macos.rs` beside `ddc.rs` and `sound_windows.rs`. Only an output per app (sound) is Windows' alone: macOS has no such setting. Batteries (`batteries*.rs`) reads Logitech devices the same way on both; Bluetooth devices and controllers come from each system, and Windows isn't told AirPods' or PlayStation controllers' levels. On a Mac an external monitor's settings need Apple silicon and a port that carries them; others get the black veil.
- All monitors are in one space (`screens.rs`): on a Mac, screens of different sharpness share no pixels otherwise.

To add one: a file here, its id in `IDS`, its state, settings and actions in `mod.rs`, and its page in `src/tools/` (listed in `src/toolspage.js`).

## Conventions

- Colours come from the tokens in `src/brand.css`; let the browser resolve them, never parse them as hex.
- Ligatures stay off on character grids.
- Keep the Rust plain: a struct and a function before a generic or a macro.

## Icons

`bun scripts/icon.js` draws the SVGs in `assets/icon/`. Then:

```sh
bun run tauri icon assets/icon/app.svg
bun scripts/icon-ico.js
bun run tauri icon assets/icon/tray.svg -o src-tauri/icons/tray/win --png 32
swift scripts/macos/svg-to-png.swift assets/icon/tray-mac.svg src-tauri/icons/tray/mac/tray.png   # on a Mac
```

Delete the generated `src-tauri/icons/android` and `ios`.
