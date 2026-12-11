### What's new

- **New wallpaper, world map:** the world's lights at night, as seen from space. It is the real picture, NASA's night-lights map, drawn in fine glowing characters on a black sea, with the centres of the big cities white-hot. The lights follow each place's own evening: they come on as night falls there and thin out to specks by day (or keep them all on, if you prefer). A wide screen shows the whole world as a rounded map; a tall one shows the part of the world round your time zone. Palettes: AfterGlow green, cool, warm, grey and purple pink.
- **How it reacts:** a message spreads out from a big city through the lights round it, then goes out again; every waiting app lights up one country in its colour. Rest your cursor on that country for a moment to mark it seen.
- **Settings → performance:** the status box is one control now. Click anywhere on it to pause or resume.

### If 0.2 doesn't suit your PC

0.1.25 stays downloadable and reads the same settings, so going back loses nothing.

1. Quit AfterGlow from its tray icon (on a Mac, its menu bar icon).
2. Download `AfterGlow_0.1.25_x64-setup.exe` (Mac: `AfterGlow_0.1.25_universal.dmg`) from the [0.1.25 release](https://github.com/wajenaqv/afterglow/releases/tag/v0.1.25) and run it over 0.2.1. If it offers to uninstall the newer version first, that's fine: leave "delete the application data" unticked.
3. Start AfterGlow. Your wallpaper, its options, apps, corners, clock and edge light are as you left them.
4. 0.1.25 will offer 0.2.1 again in the tray; nothing installs until you click it. To stop it asking, untick Settings → general → updates → "look for updates".

On a Mac, if the hover corners or the clock stop hearing the cursor after going back, allow AfterGlow again in System Settings → Privacy & Security → Accessibility (remove the old entry and add it again).

**[afterglow.heywajih.com](https://afterglow.heywajih.com)** has the install lines with a Copy button.

### Windows

Easiest: paste this into PowerShell. It downloads the installer below, installs AfterGlow for your user only (no admin) and starts it.

```powershell
irm https://raw.githubusercontent.com/wajenaqv/afterglow/main/install.ps1 | iex
```

Or download `AfterGlow_*_x64-setup.exe` below and run it. It isn't code-signed, so Windows shows "Windows protected your PC": click **More info**, then **Run anyway**. Windows may show this again even if you've let AfterGlow through before. Updating from inside AfterGlow doesn't ask.

### macOS (Apple Silicon and Intel)

Easiest: paste this into Terminal. It downloads the `.dmg` below, puts AfterGlow in Applications and opens it.

```sh
curl -fsSL https://raw.githubusercontent.com/wajenaqv/afterglow/main/install.sh | sh
```

Or download `AfterGlow_*_universal.dmg` below and drag AfterGlow to Applications. It isn't notarized by Apple, so the first time macOS says it can't check it: open **System Settings → Privacy & Security**, scroll down and click **Open Anyway**.

Want it to react to Dock badges? Switch them on in Settings → apps; macOS will ask for permission.

Quit any other live wallpaper app first, or it will cover AfterGlow.
