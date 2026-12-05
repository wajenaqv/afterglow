### What's new

- **New wallpaper, ink:** colour folded into itself like ink poured into water, drawn in glowing characters among faint stars. It drifts too slowly to see moving, only to notice it has changed. A star inside lights the ink round it, and a faint veil hangs far behind (both can be switched off). Palettes: natural, blue & gold, red and AfterGlow green. A message blooms in the folds as a drop of the app's colour; a waiting app leaves a small stain until you rest your cursor on it.
- **Fixed:** opening AfterGlow twice in the same second (a double-click on its icon) could freeze it.

**[afterglow.heywajih.com](https://afterglow.heywajih.com)** has the install lines with a Copy button.

### Windows

Easiest: paste this into PowerShell. It downloads the installer below, installs AfterGlow for your user only (no admin) and starts it.

```powershell
irm https://raw.githubusercontent.com/wajenaqv/afterglow/main/install.ps1 | iex
```

Or download `AfterGlow_*_x64-setup.exe` below and run it. It isn't code-signed, so Windows shows "Windows protected your PC": click **More info**, then **Run anyway**.

### macOS (Apple Silicon and Intel)

Easiest: paste this into Terminal. It downloads the `.dmg` below, puts AfterGlow in Applications and opens it.

```sh
curl -fsSL https://raw.githubusercontent.com/wajenaqv/afterglow/main/install.sh | sh
```

Or download `AfterGlow_*_universal.dmg` below and drag AfterGlow to Applications. It isn't notarized by Apple, so the first time macOS says it can't check it: open **System Settings → Privacy & Security**, scroll down and click **Open Anyway**.

Want it to react to Dock badges? Switch them on in Settings → apps; macOS will ask for permission.

Quit any other live wallpaper app first, or it will cover AfterGlow.
