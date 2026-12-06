# Going back to 0.1.24

For the 0.2.0 release notes (WS9-4). 0.2.0 swaps the whole wallpaper engine;
if it doesn't suit your PC, 0.1.24 stays downloadable and reads the same
settings, so going back loses nothing.

## Windows

1. Quit AfterGlow from its tray icon (Quit puts your own desktop picture back).
2. Download `AfterGlow_0.1.24_x64-setup.exe` from
   https://github.com/wajenaqv/afterglow/releases/tag/v0.1.24
   (with winget: `winget install wajenaqv.AfterGlow --version 0.1.24`).
3. Run it. It installs over 0.2.0. If it offers to uninstall the newer
   version first, that's fine: leave "delete the application data" unticked.
4. Start AfterGlow. Your wallpaper, its options, apps, corners, clock, edge
   light and everything else are as you left them.
5. 0.1.24 will find 0.2.0 again and say "0.2.0 is ready: restart to update"
   in the tray. Nothing installs until you click it. To stop it asking,
   untick Settings → general → updates → "look for updates".

## macOS

1. Quit AfterGlow from its menu bar icon.
2. Download `AfterGlow_0.1.24_universal.dmg` from the same page and drag
   AfterGlow into Applications, replacing 0.2.0.
3. Start it. If the hover corners or the clock stop hearing the cursor,
   allow AfterGlow again in System Settings → Privacy & Security →
   Accessibility (remove the old entry and add it again).
4. As on Windows: ignore "0.2.0 is ready", or untick "look for updates" (Settings → general).

## What to know

- Settings live outside the app (`%APPDATA%\com.wajenaqv.afterglow\settings.json`,
  `~/Library/Application Support/com.wajenaqv.afterglow/settings.json`), so
  no install or reinstall touches them.
- Rendering = CPU means something different in each: in 0.1.24 it is the web
  engine's canvas, in 0.2.0 the native CPU renderer. The choice is kept either way.
- Going forward again later is the same: install 0.2.0 or click the update.

## How this was checked

`scripts/windows/way-back.ps1` runs a 0.1.24 build and a 0.2.0 build as test
copies sharing one settings file: a 0.1.24 file (src-tauri/tests/fixtures/settings-0.1.24.json)
goes through 0.1.24, 0.2.0, back to 0.1.24 and forward again, and each step
must keep every value and log no unreadable settings. Not tried: the
installers themselves (the downgrade over an installed 0.2.0) and the Mac.
Tauri's NSIS installer allows downgrades by default (`allowDowngrades`), and
0.1.24's config doesn't change it.
