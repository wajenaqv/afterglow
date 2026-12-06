<!-- DRAFT for 0.2.0 (not published). Numbers: docs/release-0.2.0-numbers.md; way back: docs/way-back-to-0.1.24.md.
     Owner to check: 0.1.25 (ink, double-launch fix) is not in this build yet; if 0.2.0 ships after 0.1.25 without ink,
     say so here, and the way back should name 0.1.25. -->

### What's new

AfterGlow draws its wallpapers itself now. Until 0.1.24 each wallpaper was a web page running in a hidden browser (WebView2 on Windows); in 0.2.0 the same wallpapers are drawn by AfterGlow's own code, straight on the graphics card. They look the same as before: every wallpaper was compared picture by picture against 0.1.24.

- **Lighter on your PC:** on average AfterGlow now takes a third of the RAM it did (152 MB against 456 MB), about 40% less memory in all (212 MB against 359 MB) and less than half the CPU (5% of one core against 13%). It's one process instead of seven. Every wallpaper uses less memory; silk, drape and marble use under 1% of the CPU. Currents is the one that costs a little more (21% against 15%).
- **PCs without a usable graphics card:** if there's no graphics card AfterGlow can use, or it stops working (a driver update, a crash), AfterGlow draws on the CPU instead of leaving the desktop black. You can also choose it in Settings → performance → Rendering, which now shows what is drawing each monitor. On the CPU it needs only about 67 MB, but more CPU (about a third of one core on average with two monitors), and a few wallpapers move at a lower frame rate there: attractor, silk, drape, satin, marble, shimmer, pond and cloud sea at 6 frames a second, planet and the black hole's trails and sweep at 10. It's meant for PCs whose graphics card is the problem, not for slow PCs.
- **Settings previews:** the wallpaper cards and the first-run step show a still of each wallpaper, and the one under your cursor moves. AfterGlow draws them itself, so Settings no longer loads every wallpaper to show them.
- **Edge light:** drawn by AfterGlow too, without a browser window per monitor.
- **Fixed:** opening AfterGlow twice in the same second (a double-click on its icon) could freeze it.

<!-- Mac: built for the Mac, not yet run on one. Either leave it out of the notes, or keep this line:
- **On a Mac:** the new drawing is built for the Mac too, but it's had less testing there than on Windows. If anything looks wrong, the way back below works on a Mac as well.
-->

### If 0.2.0 doesn't suit your PC

0.1.24 stays downloadable and reads the same settings, so going back loses nothing.

1. Quit AfterGlow from its tray icon (on a Mac, its menu bar icon).
2. Download `AfterGlow_0.1.24_x64-setup.exe` (Mac: `AfterGlow_0.1.24_universal.dmg`) from the [0.1.24 release](https://github.com/wajenaqv/afterglow/releases/tag/v0.1.24) and run it over 0.2.0. If it offers to uninstall the newer version first, that's fine: leave "delete the application data" unticked.
3. Start AfterGlow. Your wallpaper, its options, apps, corners, clock and edge light are as you left them.
4. 0.1.24 will offer 0.2.0 again in the tray; nothing installs until you click it. To stop it asking, untick Settings → general → updates → "look for updates".

On a Mac, if the hover corners or the clock stop hearing the cursor after going back, allow AfterGlow again in System Settings → Privacy & Security → Accessibility (remove the old entry and add it again).

**[afterglow.heywajih.com](https://afterglow.heywajih.com)** has the install lines with a Copy button.

### Windows

Easiest: paste this into PowerShell. It downloads the installer below, installs AfterGlow for your user only (no admin) and starts it.

```powershell
irm https://raw.githubusercontent.com/wajenaqv/afterglow/main/install.ps1 | iex
```

Or download `AfterGlow_*_x64-setup.exe` below and run it. It isn't code-signed, so Windows shows "Windows protected your PC": click **More info**, then **Run anyway**. 0.2.0 is a new installer, so Windows may show this again even if you've let AfterGlow through before. Updating from inside AfterGlow doesn't ask. <!-- owner: not tried on a real update yet -->

### macOS (Apple Silicon and Intel)

Easiest: paste this into Terminal. It downloads the `.dmg` below, puts AfterGlow in Applications and opens it.

```sh
curl -fsSL https://raw.githubusercontent.com/wajenaqv/afterglow/main/install.sh | sh
```

Or download `AfterGlow_*_universal.dmg` below and drag AfterGlow to Applications. It isn't notarized by Apple, so the first time macOS says it can't check it: open **System Settings → Privacy & Security**, scroll down and click **Open Anyway**.

Want it to react to Dock badges? Switch them on in Settings → apps; macOS will ask for permission.

Quit any other live wallpaper app first, or it will cover AfterGlow.
